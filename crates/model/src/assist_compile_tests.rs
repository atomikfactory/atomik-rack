//! The compiler per op: what each op makes, what it refuses, and that the commands replay.

use super::*;
use crate::assist_ops::parse_ops;
use crate::{Document, empty_doc};
use atomik_device_sdk::Registry;
use serde_json::{Value, json};

pub(crate) fn default_registry() -> Registry {
    let mut r = Registry::new();
    atomik_devices::register_all(&mut r).expect("built-in devices register");
    r
}

const SYNTH: &str = "atomik.poly-synth";
const BAR: i64 = 4 * PPQ;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

/// A song with two synth tracks (`t1`, `t2`) and one clip of two notes on the first (`c1`).
fn fixture() -> (Document, AliasMap) {
    let reg = default_registry();
    let mut d = Document::new(empty_doc());
    for _ in 0..2 {
        d.apply(
            Command::Workflow(WorkflowCommand::CreateInstrument {
                index: usize::MAX,
                source: CreateSource::Type(SYNTH.to_owned()),
                key: None,
                options: CreateOptions::default(),
            }),
            &reg,
        )
        .unwrap();
    }
    let first = d.doc().song.tracks[0].device.clone();
    d.apply(
        Command::Song(SongCommand::AddClip {
            device: first,
            lane: 0,
            clip: Cx::note_clip(
                0,
                2 * BAR,
                vec![Note::new(0, PPQ, 48, 0.8), Note::new(PPQ, PPQ, 55, 0.6)],
                None,
            ),
        }),
        &reg,
    )
    .unwrap();
    let aliases = AliasMap::from_doc(d.doc());
    (d, aliases)
}

type Out = (Document, Compiled, RefTable);

fn run_with(
    base: &Document,
    aliases: &AliasMap,
    drafts: &dyn DraftNotes,
    ops: Value,
) -> Result<Out, CompileError> {
    run_full(base, aliases, drafts, &NoLibrary, ops)
}

pub(crate) fn run_full(
    base: &Document,
    aliases: &AliasMap,
    drafts: &dyn DraftNotes,
    library: &dyn LibraryItems,
    ops: Value,
) -> Result<Out, CompileError> {
    run_env(base, aliases, (drafts, library, &NoFindings), ops)
}

fn run_env(
    base: &Document,
    aliases: &AliasMap,
    (drafts, library, findings): (&dyn DraftNotes, &dyn LibraryItems, &dyn FindingSource),
    ops: Value,
) -> Result<Out, CompileError> {
    let reg = default_registry();
    let ops = parse_ops(&ops).expect("the ops parse");
    let mut scratch = Document::new(base.doc().clone());
    let mut refs = RefTable::new();
    let env = CompileEnv {
        registry: &reg,
        aliases,
        drafts,
        library,
        findings,
    };
    let out = compile_ops(&mut scratch, &env, &ops, &mut refs)?;
    // The commands, applied one by one to the starting song, give the song the compile ended in.
    let mut live = Document::new(base.doc().clone());
    for c in &out.commands {
        live.apply(c.clone(), &reg).expect("the commands replay");
    }
    assert_eq!(
        live.doc(),
        scratch.doc(),
        "replaying gives the compiled song"
    );
    Ok((scratch, out, refs))
}

fn run(ops: Value) -> Result<Out, CompileError> {
    let (d, a) = fixture();
    run_with(&d, &a, &NoDrafts, ops)
}

fn ok(ops: Value) -> Out {
    run(ops).unwrap_or_else(|e| panic!("{e}"))
}

fn fails(ops: Value) -> String {
    match run(ops) {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    }
}

fn notes_of(d: &Document, id: ClipId) -> Vec<Note> {
    match &d.doc().song.clip_or_take(id).unwrap().1.content {
        ClipContent::Notes(n) => n.to_vec(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn create_instrument_makes_a_track_that_is_not_armed_and_a_ref() {
    let (d, c, refs) = ok(json!([
        {"op": "create_instrument", "type_id": SYNTH, "name": "Bass", "ref": "$B"}
    ]));
    assert_eq!(d.doc().song.tracks.len(), 3);
    let RefTarget::Device(k) = &refs["$B"] else {
        panic!()
    };
    assert_eq!(d.doc().device(k).unwrap().name, "Bass");
    assert!(d.doc().song.track(k).is_some_and(|t| !t.armed));
    assert!(c.touches.tracks.contains(k) && c.touches.devices.contains(k));
    assert!(!c.destructive);
}

#[test]
fn create_instrument_refuses_what_is_not_a_built_in_instrument() {
    assert!(
        fails(json!([{"op": "create_instrument", "type_id": "atomik.eq"}]))
            .contains("not a built-in instrument")
    );
    assert!(
        fails(json!([{"op": "create_instrument", "type_id": "nope.nothing"}]))
            .contains("not a device type")
    );
    assert!(
        fails(json!([{"op": "create_instrument", "type_id": "atomik.channel"}]))
            .contains("not a built-in instrument")
    );
    assert!(
        fails(json!([{"op": "create_instrument", "type_id": "vst3.00ff"}]))
            .contains("not a device type")
    );
}

#[test]
fn add_device_puts_an_effect_on_a_tracks_chain_the_master_or_after_another() {
    let (d, _, refs) = ok(json!([
        {"op": "add_device", "type_id": "atomik.stereo-delay", "track": "t1", "ref": "$D1"},
        {"op": "add_device", "type_id": "atomik.eq", "after": "$D1", "name": "Tone", "ref": "$D2"},
        {"op": "add_device", "type_id": "atomik.saturation", "master": true}
    ]));
    let reg = default_registry();
    let RefTarget::Device(d1) = &refs["$D1"] else {
        panic!()
    };
    let RefTarget::Device(d2) = &refs["$D2"] else {
        panic!()
    };
    let t1 = d.doc().song.tracks[0].device.clone();
    let channel = d.doc().console.channel_of(&t1).unwrap().channel.clone();
    let chain = console_insert::insert_chain(d.doc(), &reg, &channel);
    assert_eq!(chain, vec![d1.clone(), d2.clone()]);
    assert_eq!(d.doc().device(d2).unwrap().name, "Tone");
    let master = d.doc().console.master.clone().unwrap();
    assert_eq!(
        console_insert::insert_chain(d.doc(), &reg, &master).len(),
        1
    );
}

#[test]
fn add_device_refuses_plugins_instruments_and_unclear_places() {
    assert!(
        fails(json!([{"op": "add_device", "type_id": SYNTH, "track": "t1"}]))
            .contains("not a built-in effect")
    );
    assert!(
        fails(json!([{"op": "add_device", "type_id": "clap.some.plugin", "track": "t1"}]))
            .contains("not a device type")
    );
    assert!(
        fails(json!([{"op": "add_device", "type_id": "atomik.eq"}])).contains("exactly one place")
    );
    assert!(
        fails(json!([{"op": "add_device", "type_id": "atomik.eq", "track": "t1", "master": true}]))
            .contains("exactly one place")
    );
    assert!(
        fails(json!([{"op": "add_device", "type_id": "atomik.eq", "after": "d1"}]))
            .contains("not on an insert chain")
    );
    assert!(
        fails(json!([{"op": "add_device", "type_id": "atomik.eq", "track": "t7"}])).contains("t7")
    );
}

#[test]
fn remove_device_is_destructive_and_leaves_the_mixer_strips_alone() {
    let (d, c, _) = ok(json!([{"op": "remove_device", "device": "t2"}]));
    assert_eq!(d.doc().song.tracks.len(), 1);
    assert!(c.destructive);
    let (d, a) = fixture();
    let strip = d.doc().console.channels[0].channel.clone();
    let alias = a.device_alias(&strip).unwrap();
    let e = run_with(
        &d,
        &a,
        &NoDrafts,
        json!([{"op": "remove_device", "device": alias}]),
    )
    .unwrap_err();
    assert!(e.message.contains("mixer strip"), "{e}");
}

#[test]
fn set_param_takes_a_key_or_a_name_and_refuses_the_rest() {
    let ops = |p: &str, v: f64| {
        json!([
            {"op": "add_device", "type_id": "atomik.stereo-delay", "track": "t1", "ref": "$D"},
            {"op": "set_param", "device": "$D", "param": p, "value": v}
        ])
    };
    let (d, c, refs) = ok(ops("time.ms", 250.0));
    let RefTarget::Device(k) = &refs["$D"] else {
        panic!()
    };
    assert_eq!(d.doc().device(k).unwrap().params["time.ms"], 250.0);
    assert!(c.touches.devices.contains(k));
    let (d, _, _) = ok(ops("feedback", 0.5));
    let RefTarget::Device(k) = &run(ops("feedback", 0.5)).unwrap().2["$D"] else {
        panic!()
    };
    assert_eq!(d.doc().device(k).unwrap().params["feedback"], 0.5);
    // By name, in any case.
    ok(ops("Time", 250.0));
    ok(ops("time", 250.0));
    let e = run(ops("Warp factor", 1.0)).unwrap_err().to_string();
    assert!(e.contains("no parameter"), "{e}");
    let e = run(ops("time.ms", 99_999.0)).unwrap_err().to_string();
    assert!(e.contains("outside 1..4000"), "{e}");
}

#[test]
fn set_tempo_and_set_key_and_the_chord_lane() {
    let (d, _, _) = ok(json!([
        {"op": "set_tempo", "bpm": 92},
        {"op": "set_key", "root": "A", "scale": "natural_minor"},
        {"op": "write_chords", "mode": "replace", "chords": [
            {"bar": 1, "symbol": "Am"}, {"bar": 2, "symbol": "F"},
            {"bar": 3, "beat": 3, "beats": 2, "symbol": "C/G"}
        ]}
    ]));
    assert_eq!(d.doc().tempo_bpm, 92.0);
    let h = &d.doc().song.harmony;
    assert_eq!(
        h.key.map(|k| (k.root, k.scale)),
        Some((9, ScaleKind::NaturalMinor))
    );
    let chords: Vec<String> = h.chords.iter().map(ChordEvent::symbol).collect();
    assert_eq!(chords, ["Am", "F", "C/G"]);
    // The first chord runs to the next one, the last to the length it was given.
    assert_eq!((h.chords[0].tick, h.chords[0].length), (0, BAR));
    assert_eq!(
        (h.chords[2].tick, h.chords[2].length),
        (2 * BAR + 2 * PPQ, 2 * PPQ)
    );
    assert!(fails(json!([{"op": "set_tempo", "bpm": 5}])).contains("out of range"));
    assert!(fails(json!([{"op": "set_key", "root": "H", "scale": "major"}])).contains("note name"));
    assert!(fails(json!([{"op": "set_key", "root": "A", "scale": "minor"}])).contains("scale id"));
}

#[test]
fn set_song_end_makes_the_song_that_many_bars_long() {
    let (d, _, _) = ok(json!([{"op": "set_song_end", "bar": 16}]));
    assert_eq!(d.doc().song.end_tick(), 16 * BAR);
    let (d, _, _) = ok(json!([{"op": "set_song_end", "bar": 4}]));
    assert_eq!(d.doc().song.end_tick(), 4 * BAR);
    assert!(fails(json!([{"op": "set_song_end", "bar": 0}])).len() > 5);
    assert!(fails(json!([{"op": "set_song_end", "bar": 99999}])).contains("outside"));
}

#[test]
fn chords_merge_into_gaps_and_replace_a_span_and_refuse_bad_input() {
    let base = json!({"op": "write_chords", "mode": "replace", "chords": [
        {"bar": 1, "symbol": "C"}, {"bar": 3, "symbol": "G"}]});
    let (d, a0) = fixture();
    let d0 = run_with(&d, &a0, &NoDrafts, json!([base])).unwrap().0;
    let merged = run_with(
        &d0,
        &a0,
        &NoDrafts,
        json!([{"op": "write_chords", "mode": "merge", "chords": [{"bar": 1, "beats": 16, "symbol": "Dm"}]}]),
    )
    .unwrap()
    .0;
    let names: Vec<String> = merged
        .doc()
        .song
        .harmony
        .chords
        .iter()
        .map(ChordEvent::symbol)
        .collect();
    // Dm only fills what C and G left free (bar 2 and from bar 4 on).
    assert_eq!(names[0], "C");
    assert!(names.contains(&"Dm".to_owned()) && names.contains(&"G".to_owned()));
    assert!(
        fails(json!([{"op": "write_chords", "mode": "replace", "chords": []}]))
            .contains("no chords")
    );
    assert!(fails(json!([{"op": "write_chords", "mode": "replace", "chords": [{"bar": 1, "symbol": "Xyz"}]}])).contains("Xyz"));
    assert!(fails(json!([{"op": "write_chords", "mode": "replace", "chords": [{"bar": 1, "beat": 5, "symbol": "C"}]}])).contains("beat 5"));
    assert!(fails(json!([{"op": "write_chords", "mode": "replace", "chords": [{"bar": 0, "symbol": "C"}]}])).contains("bar 0"));
    assert!(
        fails(json!([{"op": "write_chords", "mode": "replace", "chords": [
        {"bar": 1, "beats": 8, "symbol": "C"}, {"bar": 2, "symbol": "G"}]}]))
        .contains("runs into the next")
    );
}

#[test]
fn markers_and_sections_sit_on_bar_lines() {
    let (d, _, _) = ok(json!([
        {"op": "add_marker", "bar": 5, "name": "Drop"},
        {"op": "add_section", "name": "verse", "from_bar": 1, "to_bar": 8}
    ]));
    let song = &d.doc().song;
    assert_eq!(
        (song.markers[0].tick, song.markers[0].name.as_str()),
        (4 * BAR, "Drop")
    );
    assert_eq!((song.ranges[0].start, song.ranges[0].end), (0, 8 * BAR));
    assert!(
        fails(json!([{"op": "add_section", "name": "x", "from_bar": 4, "to_bar": 2}]))
            .contains("before it starts")
    );
    assert!(
        fails(json!([{"op": "add_marker", "bar": 0, "name": "x"}])).contains("bars count from 1")
    );
    assert!(fails(json!([{"op": "add_marker", "bar": 1, "name": " "}])).contains("empty"));
}

#[test]
fn a_note_lane_is_named_ai_and_a_clip_goes_on_it() {
    let (d, c, refs) = ok(json!([
        {"op": "add_note_lane", "track": "t2", "name": "bass drop", "ref": "$L"},
        {"op": "add_clip", "lane": "$L", "start_bar": 25, "bars": 16, "name": "bass",
         "notes": [{"start": 0, "len": 1, "key": "A1"}, {"start": 1, "len": 0.5, "key": 33, "vel": 90}],
         "ref": "$C"}
    ]));
    let RefTarget::Lane(t, i) = &refs["$L"] else {
        panic!()
    };
    let lane = &d.doc().song.track(t).unwrap().lanes[*i];
    assert_eq!(lane.name.as_deref(), Some("AI: bass drop"));
    let RefTarget::Clip(id) = &refs["$C"] else {
        panic!()
    };
    let clip = d.doc().song.clip(*id).unwrap().2;
    assert_eq!((clip.start, clip.length), (24 * BAR, 16 * BAR));
    assert_eq!(clip.name.as_deref(), Some("bass"));
    let notes = notes_of(&d, *id);
    assert_eq!(notes.len(), 2);
    assert_eq!((notes[0].tick, notes[0].key), (0, 33));
    assert!((notes[1].velocity - 90.0 / 127.0).abs() < 1e-6);
    assert!(c.touches.clips.contains(id) && c.touches.tracks.contains(t));
    assert_eq!(c.notes, 2);
    // The prefix is not doubled, and a long name is refused.
    let (d, _, _) = ok(json!([{"op": "add_note_lane", "track": "t1", "name": "AI: pad"}]));
    assert!(
        d.doc().song.tracks[0]
            .lanes
            .iter()
            .any(|l| l.name.as_deref() == Some("AI: pad"))
    );
    assert!(
        fails(json!([{"op": "add_note_lane", "track": "t1", "name": "x".repeat(40)}]))
            .contains("longer than 32")
    );
}

#[test]
fn clips_refuse_what_the_song_cannot_hold() {
    let lane = json!({"op": "add_note_lane", "track": "t1", "name": "x", "ref": "$L"});
    let clip = |extra: Value| {
        let mut c = json!({"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2, "notes": []});
        for (k, v) in extra.as_object().unwrap() {
            c[k] = v.clone();
        }
        json!([lane.clone(), c])
    };
    assert!(fails(clip(json!({"bars": 0}))).contains("`bars`"));
    assert!(fails(clip(json!({"start_bar": 0}))).contains("bars count from 1"));
    assert!(
        fails(clip(json!({"notes": [{"start": 9, "len": 1, "key": 60}]})))
            .contains("after the end")
    );
    assert!(
        fails(clip(json!({"notes": [{"start": 0, "len": 0, "key": 60}]})))
            .contains("len must be above 0")
    );
    assert!(fails(clip(json!({"notes": [{"start": 0, "len": 1, "key": 200}]}))).contains("note 1"));
    assert!(
        fails(clip(
            json!({"notes": [{"start": 0, "len": 1, "key": 60, "vel": 0}]})
        ))
        .contains("vel")
    );
    assert!(fails(clip(json!({"notes": "draft:g9"}))).contains("not a draft"));
    // A note that runs past the end of its clip is cut to it.
    let (d, _, refs) = ok(clip(
        json!({"ref": "$C", "notes": [{"start": 7, "len": 4, "key": 60}]}),
    ));
    let RefTarget::Clip(id) = &refs["$C"] else {
        panic!()
    };
    assert_eq!(notes_of(&d, *id)[0].length, PPQ);
    // Not a note lane (an unknown lane, a clip as a lane).
    assert!(
        fails(json!([{"op": "add_clip", "lane": "t1.l9", "start_bar": 1, "bars": 1, "notes": []}]))
            .contains("the track has")
    );
    assert!(
        fails(json!([{"op": "add_clip", "lane": "c1", "start_bar": 1, "bars": 1, "notes": []}]))
            .contains("not a valid name")
    );
}

#[test]
fn a_track_as_a_lane_means_its_first_note_lane_and_a_bad_name_says_what_to_write() {
    // The $ref of a new instrument, and a track alias, both take the track's first note lane.
    let (d, _, refs) = ok(json!([
        {"op": "create_instrument", "type_id": SYNTH, "name": "Drums", "ref": "$drums"},
        {"op": "add_clip", "lane": "$drums", "start_bar": 1, "bars": 1, "notes": [], "ref": "$C"},
        {"op": "add_clip", "lane": "t1", "start_bar": 1, "bars": 1, "notes": [], "ref": "$D"}
    ]));
    for name in ["$C", "$D"] {
        let RefTarget::Clip(id) = &refs[name] else {
            panic!("{name}")
        };
        assert!(d.doc().song.clip_or_take(*id).is_some(), "{name}");
    }
    // A plain name is refused with the forms that work.
    let e =
        fails(json!([{"op": "add_clip", "lane": "Drums", "start_bar": 1, "bars": 1, "notes": []}]));
    assert!(e.contains("`Drums` is not a valid name here"), "{e}");
    assert!(e.contains("t3.l1") && e.contains("$drums"), "{e}");
}

#[test]
fn drafts_supply_the_notes() {
    let (d, a) = fixture();
    let mut drafts = BTreeMap::new();
    drafts.insert(
        "draft:g3".to_owned(),
        vec![NoteSpec {
            start: 0.0,
            len: 1.0,
            key: KeySpec::Midi(40),
            vel: 100,
        }],
    );
    let (after, c, refs) = run_with(
        &d,
        &a,
        &drafts,
        json!([{"op": "add_clip", "lane": "t2.l1", "start_bar": 1, "bars": 1, "notes": "draft:g3", "ref": "$C"}]),
    )
    .unwrap();
    let RefTarget::Clip(id) = &refs["$C"] else {
        panic!()
    };
    assert_eq!(notes_of(&after, *id).len(), 1);
    assert_eq!(c.notes, 1);
}

#[test]
fn write_notes_replaces_or_merges() {
    let (d, c, _) = ok(json!([
        {"op": "write_notes", "clip": "c1", "mode": "replace", "notes": [{"start": 2, "len": 1, "key": 60}]}
    ]));
    let id = d.doc().song.tracks[0].lanes[0].clips[0].id;
    assert_eq!(notes_of(&d, id).len(), 1);
    assert!(c.destructive);
    let (d, c, _) = ok(json!([
        {"op": "write_notes", "clip": "c1", "mode": "merge", "notes": [{"start": 2, "len": 1, "key": 60}]}
    ]));
    assert_eq!(notes_of(&d, id).len(), 3);
    assert!(!c.destructive);
    assert!(
        fails(json!([{"op": "write_notes", "clip": "c77", "mode": "merge", "notes": []}]))
            .contains("c77")
    );
}

#[test]
fn note_tools_run_on_a_clip() {
    let (d, _, _) = ok(
        json!([{"op": "note_tool", "clip": "c1", "tool": {"tool": "transpose", "semitones": 12}}]),
    );
    let id = d.doc().song.tracks[0].lanes[0].clips[0].id;
    assert_eq!(
        notes_of(&d, id).iter().map(|n| n.key).collect::<Vec<_>>(),
        [60, 67]
    );
    let (d, _, _) = ok(
        json!([{"op": "note_tool", "clip": "c1", "tool": {"tool": "set_velocity", "vel": 127}}]),
    );
    assert!(
        notes_of(&d, id)
            .iter()
            .all(|n| (n.velocity - 1.0).abs() < 1e-6)
    );
    let (d, _, _) = ok(json!([{"op": "note_tool", "clip": "c1",
        "tool": {"tool": "quantize", "grid_beats": 0.5, "humanize_time": 0.3, "seed": 4}}]));
    assert_eq!(notes_of(&d, id).len(), 2);
    assert!(
        fails(
            json!([{"op": "note_tool", "clip": "c1", "tool": {"tool": "set_velocity", "vel": 0}}])
        )
        .contains("velocity")
    );
    assert!(fails(json!([{"op": "note_tool", "clip": "c1", "tool": {"tool": "scale_velocity", "factor": 99}}])).contains("velocity scale"));
}

#[test]
fn clips_move_duplicate_and_delete() {
    let (d, c, refs) = ok(json!([
        {"op": "duplicate_clip", "clip": "c1", "start_bar": 5, "ref": "$D"},
        {"op": "move_clip", "clip": "$D", "start_bar": 9},
        {"op": "delete_clip", "clip": "c1"}
    ]));
    let RefTarget::Clip(copy) = &refs["$D"] else {
        panic!()
    };
    let lane = &d.doc().song.tracks[0].lanes[0];
    assert_eq!(lane.clips.len(), 1);
    assert_eq!(lane.clips[0].id, *copy);
    assert_eq!(lane.clips[0].start, 8 * BAR);
    assert!(c.destructive);
    assert!(
        fails(json!([{"op": "move_clip", "clip": "c1", "start_bar": 0}]))
            .contains("bars count from 1")
    );
}

#[test]
fn a_take_goes_over_a_clip_which_stays_under_it() {
    let (d, c, refs) = ok(json!([
        {"op": "add_take", "clip": "c1", "ref": "$T",
         "notes": [{"start": 0, "len": 1, "key": 52}]},
        {"op": "add_take", "clip": "$T", "ref": "$T2",
         "notes": [{"start": 0, "len": 1, "key": 53}]}
    ]));
    let song = &d.doc().song;
    let groups: Vec<_> = song.take_groups().collect();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].2.takes.len(), 3);
    let RefTarget::Clip(t2) = &refs["$T2"] else {
        panic!()
    };
    assert_eq!(groups[0].2.takes.last().unwrap().id, *t2);
    assert!(c.touches.clips.contains(t2));
    assert!(!c.destructive);
}

#[test]
fn set_mix_sets_the_channel_in_the_units_a_person_says() {
    let (d, c, _) = ok(json!([
        {"op": "set_mix", "track": "t1", "fader_db": 0, "pan": -0.5, "mute": true},
        {"op": "set_mix", "track": "t2", "fader_db": -6, "solo": true, "send": {"slot": 2, "level_db": -12}}
    ]));
    let ch = |t: usize| {
        let key = d.doc().song.tracks[t].device.clone();
        d.doc()
            .device(&d.doc().console.channel_of(&key).unwrap().channel)
            .unwrap()
            .params
            .clone()
    };
    let (a, b) = (ch(0), ch(1));
    assert!((a["fader"] - 0.75).abs() < 1e-6);
    assert_eq!((a["pan"], a["mute"]), (-0.5, 1.0));
    assert!((b["fader"] - 0.75 * 10f32.powf(-6.0 / 60.0)).abs() < 1e-5);
    assert_eq!(
        (b["solo"], b["send2.level"], b["send2.on"]),
        (1.0, -12.0, 1.0)
    );
    assert!(!c.destructive);
    assert!(fails(json!([{"op": "set_mix", "track": "t1"}])).contains("changes nothing"));
    assert!(fails(json!([{"op": "set_mix", "track": "t1", "fader_db": 9}])).contains("+7.5"));
    assert!(fails(json!([{"op": "set_mix", "track": "t1", "pan": 2}])).contains("pan"));
    assert!(
        fails(json!([{"op": "set_mix", "track": "t1", "send": {"slot": 9, "level_db": 0}}]))
            .contains("slot")
    );
}

/// One small use of every op there is: no op name is left reserved, each one compiles or says
/// why it cannot (never "not available").
#[test]
fn every_op_name_compiles_to_something() {
    let uses = [
        json!({"op": "create_instrument", "type_id": SYNTH}),
        json!({"op": "add_device", "type_id": "atomik.stereo-delay", "track": "t1"}),
        json!({"op": "remove_device", "device": "d1"}),
        json!({"op": "set_param", "device": "d1", "param": "volume", "value": 0.5}),
        json!({"op": "set_tempo", "bpm": 100}),
        json!({"op": "set_song_end", "bar": 8}),
        json!({"op": "set_key", "root": "C", "scale": "major"}),
        json!({"op": "write_chords", "chords": [{"bar": 1, "symbol": "C"}], "mode": "merge"}),
        json!({"op": "add_marker", "bar": 1, "name": "a"}),
        json!({"op": "add_section", "name": "a", "from_bar": 1, "to_bar": 2}),
        json!({"op": "add_note_lane", "track": "t1", "name": "a"}),
        json!({"op": "add_clip", "lane": "t1.l1", "start_bar": 9, "bars": 1, "notes": []}),
        json!({"op": "write_notes", "clip": "c1", "notes": [], "mode": "merge"}),
        json!({"op": "note_tool", "clip": "c1", "tool": {"tool": "legato"}}),
        json!({"op": "move_clip", "clip": "c1", "start_bar": 3}),
        json!({"op": "duplicate_clip", "clip": "c1", "start_bar": 5}),
        json!({"op": "delete_clip", "clip": "c1"}),
        json!({"op": "add_take", "clip": "c1", "notes": []}),
        json!({"op": "set_mix", "track": "t1", "fader_db": -3}),
        json!({"op": "connect", "from": {"device": "d1", "port": "out"}, "to": {"device": "d2", "port": "in"}}),
        json!({"op": "disconnect", "to": {"device": "d1", "port": "in"}}),
        json!({"op": "create_bus", "name": "a"}),
        json!({"op": "route_to_bus", "strip": "t1", "bus": "master"}),
        json!({"op": "add_return", "type_id": "atomik.stereo-delay"}),
        json!({"op": "sidechain", "effect": "d1", "source": "t1"}),
        json!({"op": "copy_range", "from_bar": 1, "to_bar": 2, "at_bar": 5}),
        json!({"op": "move_range", "from_bar": 1, "to_bar": 2, "at_bar": 5}),
        json!({"op": "insert_bars", "at_bar": 1, "count": 1}),
        json!({"op": "delete_bars", "from_bar": 1, "to_bar": 1}),
        json!({"op": "duplicate_section", "section": "s1"}),
        json!({"op": "load_library_item", "item": "lib1"}),
        json!({"op": "apply_fix", "finding": "f1"}),
        json!({"op": "run_command", "id": "file.save"}),
    ];
    let mut names = BTreeSet::new();
    for u in uses {
        let op = parse_ops(&json!([u.clone()]))
            .expect("the op parses")
            .remove(0);
        names.insert(op.name());
        if let Err(e) = run(json!([u])) {
            assert!(
                !e.message.contains("not available yet"),
                "{} is still reserved: {e}",
                op.name()
            );
        }
    }
    // The model is told of exactly these ops: none missing, none that does not exist.
    let told: BTreeSet<&str> = crate::assist_ops::op_help().map(|h| h.name).collect();
    assert_eq!(
        names, told,
        "one use per op name, and one line per op for the model"
    );
}

/// A fake findings store: the fixes by id.
struct Fixes(BTreeMap<String, Result<FixPlan, String>>);

impl FindingSource for Fixes {
    fn fix(
        &self,
        id: &str,
        _doc: &RackDoc,
        _registry: &Registry,
        options: FixOptions,
    ) -> Result<FixPlan, String> {
        match self.0.get(id) {
            None => Err(format!("`{id}` is not a finding")),
            Some(Ok(plan)) => {
                let mut plan = plan.clone();
                if let Some(band) = options.band {
                    plan.message = format!("{} (band {band})", plan.message);
                }
                Ok(plan)
            }
            Some(Err(e)) => Err(e.clone()),
        }
    }
}

fn run_findings(findings: &dyn FindingSource, ops: Value) -> Result<Out, CompileError> {
    let (d, a) = fixture();
    run_env(&d, &a, (&NoDrafts, &NoLibrary, findings), ops)
}

/// A fix as the buttons build one: a device is added to a strip's chain, then a parameter of it
/// is set (the device's key is known once the model has added it).
fn delay_fix(d: &Document) -> (FixPlan, DeviceKey) {
    let reg = default_registry();
    let channel = d.doc().console.channels[0].channel.clone();
    let mut scratch = Document::new(d.doc().clone());
    let before: Vec<DeviceKey> = scratch
        .doc()
        .devices
        .iter()
        .map(|x| x.key.clone())
        .collect();
    let add = Command::Console(ConsoleCommand::SetInsert {
        channel,
        slot: 0,
        effect: Some(InsertEffect::New {
            type_id: "atomik.stereo-delay".to_owned(),
        }),
    });
    scratch.apply(add.clone(), &reg).unwrap();
    let new = scratch
        .doc()
        .devices
        .iter()
        .find(|x| !before.contains(&x.key))
        .unwrap()
        .key
        .clone();
    let set = Command::SetParam {
        key: new.clone(),
        param: "feedback".to_owned(),
        value: 0.25,
        merge: None,
    };
    (
        FixPlan {
            commands: vec![add, set],
            message: "added a delay".to_owned(),
            destructive: false,
        },
        new,
    )
}

#[test]
fn apply_fix_compiles_the_fixes_commands_and_replays() {
    let (d, _) = fixture();
    let (plan, new) = delay_fix(&d);
    let source = Fixes(BTreeMap::from([("f3".to_owned(), Ok(plan.clone()))]));
    let (after, c, _) = run_findings(&source, json!([{"op": "apply_fix", "finding": "f3"}]))
        .unwrap_or_else(|e| panic!("{e}"));
    // The compile hands back exactly the commands the fix was built with.
    assert_eq!(c.commands, plan.commands);
    assert_eq!(after.doc().device(&new).unwrap().params["feedback"], 0.25);
    assert!(!c.destructive);
    assert!(c.touches.devices.contains(&new));
    let e = run_findings(&source, json!([{"op": "apply_fix", "finding": "f9"}]))
        .unwrap_err()
        .to_string();
    assert!(e.contains("op 1 (apply_fix)") && e.contains("f9"), "{e}");
}

#[test]
fn apply_fix_with_no_findings_says_so_and_options_reach_the_fix() {
    let e = fails(json!([{"op": "apply_fix", "finding": "f1"}]));
    assert!(e.contains("not a finding"), "{e}");
    let (d, _) = fixture();
    let (plan, _) = delay_fix(&d);
    let source = Fixes(BTreeMap::from([("f3".to_owned(), Ok(plan))]));
    run_findings(
        &source,
        json!([{"op": "apply_fix", "finding": "f3", "options": {"band": 2}}]),
    )
    .unwrap();
}

#[test]
fn a_stale_fix_is_a_sentence_for_the_model() {
    let (d, _) = fixture();
    let (plan, _) = delay_fix(&d);
    // The fix names a device the song does not have (the song changed since the analysis).
    let mut stale = plan.clone();
    stale.commands = vec![Command::SetParam {
        key: key("gone"),
        param: "feedback".to_owned(),
        value: 0.1,
        merge: None,
    }];
    let source = Fixes(BTreeMap::from([
        ("f1".to_owned(), Ok(stale)),
        (
            "f2".to_owned(),
            Err("the device is no longer on the chain of Bass: run the check again".to_owned()),
        ),
    ]));
    let e = run_findings(&source, json!([{"op": "apply_fix", "finding": "f1"}]))
        .unwrap_err()
        .to_string();
    assert!(e.contains("no longer applies") && e.contains("f1"), "{e}");
    let e = run_findings(&source, json!([{"op": "apply_fix", "finding": "f2"}]))
        .unwrap_err()
        .to_string();
    assert!(e.contains("run the check again"), "{e}");
}

#[test]
fn a_destructive_fix_marks_the_compile_destructive() {
    let (d, _) = fixture();
    let (mut plan, _) = delay_fix(&d);
    plan.destructive = true;
    let source = Fixes(BTreeMap::from([("f3".to_owned(), Ok(plan))]));
    let (_, c, _) = run_findings(&source, json!([{"op": "apply_fix", "finding": "f3"}])).unwrap();
    assert!(c.destructive);
}

#[test]
fn names_must_exist_and_refs_must_be_made_first() {
    let e = fails(json!([{"op": "set_mix", "track": "t9", "fader_db": 0}]));
    assert!(e.contains("op 1 (set_mix)") && e.contains("t9"), "{e}");
    assert!(
        fails(json!([{"op": "set_mix", "track": "d1", "fader_db": 0}]))
            .contains("not a valid name")
    );
    assert!(
        fails(json!([{"op": "add_clip", "lane": "$Nope", "start_bar": 1, "bars": 1, "notes": []}]))
            .contains("earlier op")
    );
    assert!(
        fails(json!([
            {"op": "add_note_lane", "track": "t1", "name": "a", "ref": "$L"},
            {"op": "add_note_lane", "track": "t1", "name": "b", "ref": "$L"}
        ]))
        .contains("twice")
    );
    assert!(
        fails(json!([{"op": "add_note_lane", "track": "t1", "name": "a", "ref": "L1"}]))
            .contains("not a valid ref")
    );
    // A ref of one kind is not another.
    assert!(
        fails(json!([
            {"op": "add_note_lane", "track": "t1", "name": "a", "ref": "$L"},
            {"op": "set_mix", "track": "$L", "fader_db": 0}
        ]))
        .contains("not a track")
    );
}

#[test]
fn the_same_ops_on_the_same_song_compile_to_the_same_commands() {
    let ops = json!([
        {"op": "create_instrument", "type_id": SYNTH, "ref": "$T"},
        {"op": "add_note_lane", "track": "$T", "name": "x", "ref": "$L"},
        {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2, "notes": [{"start": 0, "len": 1, "key": 50}]},
        {"op": "set_tempo", "bpm": 100}
    ]);
    let (d, a) = fixture();
    let one = run_with(&d, &a, &NoDrafts, ops.clone()).unwrap().1;
    let two = run_with(&d, &a, &NoDrafts, ops).unwrap().1;
    assert_eq!(one, two);
    let _ = key("unused");
}

#[path = "assist_library_tests.rs"]
mod library;

// ------------------------------------------------------------------ run_command

/// The fixture song plus a second clip (`c2`, bar 4, one bar) on the first track, so clips can
/// be joined and extended, and a second (empty) note lane `t1.l2`.
fn command_fixture() -> (Document, AliasMap) {
    let (mut d, _) = fixture();
    let reg = default_registry();
    let first = d.doc().song.tracks[0].device.clone();
    d.apply(
        Command::Song(SongCommand::AddClip {
            device: first.clone(),
            lane: 0,
            clip: Cx::note_clip(3 * BAR, BAR, vec![Note::new(0, PPQ, 50, 0.7)], None),
        }),
        &reg,
    )
    .unwrap();
    let lanes = d.doc().song.tracks[0].lanes.len();
    d.apply(
        Command::Song(SongCommand::AddNoteLane {
            device: first,
            name: None,
        }),
        &reg,
    )
    .unwrap();
    assert_eq!(d.doc().song.tracks[0].lanes.len(), lanes + 1);
    let aliases = AliasMap::from_doc(d.doc());
    (d, aliases)
}

fn run_op(id: &str, args: Value) -> Value {
    json!([{"op": "run_command", "id": id, "args": args}])
}

/// One valid use of each allowed command on the command fixture, in the order of the list.
pub(crate) fn command_cases() -> Vec<(&'static str, Value)> {
    vec![
        (
            "sequencer.clip_color",
            run_op(
                "sequencer.clip_color",
                json!({"clips": ["c1", "c2"], "color": "blue"}),
            ),
        ),
        (
            "sequencer.extend_to_next_clip",
            run_op("sequencer.extend_to_next_clip", json!({"clips": ["c1"]})),
        ),
        (
            "sequencer.extend_to_previous_clip",
            run_op(
                "sequencer.extend_to_previous_clip",
                json!({"clips": ["c2"]}),
            ),
        ),
        (
            "sequencer.join",
            run_op("sequencer.join", json!({"clips": ["c1", "c2"]})),
        ),
        (
            "sequencer.lane_color",
            run_op(
                "sequencer.lane_color",
                json!({"lane": "t1.l1", "color": "green"}),
            ),
        ),
        (
            "sequencer.reverse_clips",
            run_op(
                "sequencer.reverse_clips",
                json!({"clips": ["c1"], "mode": "bars"}),
            ),
        ),
        (
            "sequencer.split_at_playhead",
            run_op(
                "sequencer.split_at_playhead",
                json!({"clips": ["c1"], "bar": 2}),
            ),
        ),
        (
            "sequencer.toggle_lane_mute",
            run_op(
                "sequencer.toggle_lane_mute",
                json!({"lane": "t1.l2", "muted": true}),
            ),
        ),
        (
            "sequencer.toggle_mute",
            run_op(
                "sequencer.toggle_mute",
                json!({"clips": ["c2"], "muted": true}),
            ),
        ),
        (
            "sequencer.track_color",
            run_op(
                "sequencer.track_color",
                json!({"tracks": ["t1", "t2"], "color": "red"}),
            ),
        ),
        (
            "sequencer.track_tool",
            run_op(
                "sequencer.track_tool",
                json!({"tracks": ["t1"], "tool": "transpose:12"}),
            ),
        ),
    ]
}

#[test]
fn every_allowed_command_has_a_case_and_the_cases_name_only_allowed_commands() {
    let cases = command_cases();
    let ids: Vec<&str> = cases.iter().map(|(id, _)| *id).collect();
    let allowed: Vec<&str> = crate::assist_commands::ALLOWED
        .iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, allowed);
}

#[test]
fn every_allowed_command_compiles_and_is_one_undo_step_that_undo_restores() {
    let reg = default_registry();
    for (id, ops) in command_cases() {
        let (d, a) = command_fixture();
        let (scratch, compiled, _) = run_with(&d, &a, &NoDrafts, ops).unwrap_or_else(|e| {
            panic!("{id}: {e}");
        });
        assert!(!compiled.commands.is_empty(), "{id}");
        assert!(!compiled.destructive, "{id}");
        assert_ne!(scratch.doc(), d.doc(), "{id} changed nothing");
        // As a trial, the way a preview and an accept apply it: one undo step.
        let mut live = Document::new(d.doc().clone());
        let depth = live.undo_depth();
        for c in &compiled.commands {
            live.apply_trial(c.clone(), &reg).unwrap();
        }
        live.commit_trial();
        assert_eq!(live.undo_depth(), depth + 1, "{id}: one undo step");
        assert_eq!(live.doc(), scratch.doc(), "{id}");
        assert!(live.undo().is_some(), "{id}");
        assert_eq!(live.doc(), d.doc(), "{id}: undo restores the song");
    }
}

#[test]
fn a_command_off_the_list_is_refused_with_a_sentence_naming_the_allowed_ones() {
    for id in [
        "file.save",
        "file.open",
        "edit.undo",
        "transport.play",
        "audio.plugins",
        "view.theme",
        "sequencer.audio_normalise",
        "not.a.command",
        "",
    ] {
        let e = fails(json!([{"op": "run_command", "id": id}]));
        assert!(
            e.contains("op 1 (run_command)")
                && e.contains("is not a command the assistant may run")
                && e.contains("sequencer.join"),
            "{id}: {e}"
        );
    }
}

#[test]
fn run_command_checks_its_arguments_and_the_things_it_names() {
    let f = |id: &str, args: Value| fails(run_op(id, args));
    assert!(f("sequencer.join", json!({"clips": ["c1"]})).contains("two or more"));
    assert!(f("sequencer.join", json!({})).contains("needs `clips`"));
    assert!(f("sequencer.join", json!({"clips": ["c1", "c9"]})).contains("c9"));
    assert!(
        f(
            "sequencer.reverse_clips",
            json!({"clips": ["c1"], "mode": "default"})
        )
        .contains("`bars` or `starts`")
    );
    assert!(
        f(
            "sequencer.reverse_clips",
            json!({"clips": ["c1"], "mode": "bars", "bar": 2})
        )
        .contains("does not take `bar`")
    );
    assert!(f("sequencer.toggle_mute", json!({"clips": ["c1"]})).contains("needs `muted`"));
    assert!(
        f(
            "sequencer.clip_color",
            json!({"clips": ["c1"], "color": "pink"})
        )
        .contains("pink")
    );
    assert!(
        f(
            "sequencer.track_color",
            json!({"tracks": ["t1"], "color": "custom"})
        )
        .contains("custom")
    );
    assert!(
        f(
            "sequencer.track_tool",
            json!({"tracks": ["t1"], "tool": "quantize"})
        )
        .contains("grid_beats")
    );
    assert!(
        f(
            "sequencer.track_tool",
            json!({"tracks": ["t1"], "tool": "delete_all"})
        )
        .contains("not a track tool")
    );
    assert!(
        f(
            "sequencer.track_tool",
            json!({"tracks": ["t2"], "tool": "legato:gap"})
        )
        .contains("no note clips")
    );
    assert!(
        f(
            "sequencer.split_at_playhead",
            json!({"clips": ["c1"], "bar": 0})
        )
        .contains("bars count from 1")
    );
    assert!(
        f(
            "sequencer.lane_color",
            json!({"lane": "t1.l9", "color": "red"})
        )
        .contains("t1.l9")
    );
}

#[test]
fn run_command_acts_on_what_it_names_and_nothing_else() {
    let (d, a) = command_fixture();
    let c1 = a.clip("c1").unwrap();
    let c2 = a.clip("c2").unwrap();
    let one = run_op(
        "sequencer.reverse_clips",
        json!({"clips": ["c1"], "mode": "starts"}),
    );
    let (scratch, compiled, _) = run_with(&d, &a, &NoDrafts, one.clone()).unwrap();
    assert_eq!(
        scratch.doc().song.clip(c2).unwrap().2,
        d.doc().song.clip(c2).unwrap().2,
        "the other clip is untouched"
    );
    assert_ne!(
        scratch.doc().song.clip(c1).unwrap().2,
        d.doc().song.clip(c1).unwrap().2
    );
    assert!(compiled.touches.clips.contains(&c1) && !compiled.touches.clips.contains(&c2));
    // Two reverses give the clip back.
    let mut twice = one.as_array().unwrap().clone();
    twice.extend(one.as_array().unwrap().clone());
    let (back, _, _) = run_with(&d, &a, &NoDrafts, Value::Array(twice)).unwrap();
    assert_eq!(
        back.doc().song.clip(c1).unwrap().2,
        d.doc().song.clip(c1).unwrap().2
    );
}

#[test]
fn run_command_uses_refs_and_a_quantize_and_a_reverse_follow_a_new_clip() {
    let ops = json!([
        {"op": "add_note_lane", "track": "t2", "name": "lead", "ref": "$L"},
        {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2, "ref": "$C",
         "notes": [{"start": 0.1, "len": 1, "key": 60}, {"start": 1.9, "len": 1, "key": 64}]},
        {"op": "run_command", "id": "sequencer.track_tool",
         "args": {"tracks": ["t2"], "tool": "quantize", "grid_beats": 0.5}},
        {"op": "run_command", "id": "sequencer.reverse_clips",
         "args": {"clips": ["$C"], "mode": "bars"}}
    ]);
    let (d, c, refs) = ok(ops);
    let RefTarget::Clip(id) = &refs["$C"] else {
        panic!()
    };
    assert_eq!(notes_of(&d, *id).len(), 2);
    assert!(c.touches.clips.contains(id));
}

#[test]
fn a_split_names_its_right_half_so_later_ops_can_reverse_it() {
    let ops = json!([
        {"op": "add_note_lane", "track": "t2", "name": "lead", "ref": "$L"},
        {"op": "add_clip", "lane": "$L", "start_bar": 1, "bars": 2, "ref": "$C",
         "notes": [{"start": 0, "len": 1, "key": 60}, {"start": 5, "len": 1, "key": 62},
                   {"start": 6.5, "len": 1, "key": 64}]},
        {"op": "run_command", "id": "sequencer.split_at_playhead",
         "args": {"clips": ["$C"], "bar": 2}, "ref": "$R"},
        {"op": "run_command", "id": "sequencer.reverse_clips",
         "args": {"clips": ["$R"], "mode": "bars"}}
    ]);
    let (d, c, refs) = ok(ops);
    let RefTarget::Clip(right) = &refs["$R"] else {
        panic!()
    };
    let (_, _, clip) = d.doc().song.clip(*right).unwrap();
    assert_eq!((clip.start, clip.length), (BAR, BAR));
    assert!(c.touches.clips.contains(right));
    // A ref is for one clip split only.
    assert!(
        fails(json!([{"op": "run_command", "id": "sequencer.join",
            "args": {"clips": ["c1", "c2"]}, "ref": "$R"}]))
        .contains("right half")
    );
    assert!(
        fails(
            json!([{"op": "run_command", "id": "sequencer.reverse_clips",
            "args": {"clips": ["c1"], "mode": "bars"}, "ref": "$R"}])
        )
        .contains("right half")
    );
}

#[test]
fn track_tools_do_what_the_arguments_say() {
    let (d, a) = command_fixture();
    let c1 = a.clip("c1").unwrap();
    let before = notes_of(&d, c1);
    let try_tool = |tool: &str| {
        let ops = run_op(
            "sequencer.track_tool",
            json!({"tracks": ["t1"], "tool": tool}),
        );
        run_with(&d, &a, &NoDrafts, ops)
    };
    let run_tool = |tool: &str| try_tool(tool).unwrap_or_else(|e| panic!("{tool}: {e}")).0;
    assert_eq!(
        notes_of(&run_tool("transpose:12"), c1)[0].key,
        before[0].key + 12
    );
    assert_eq!(
        notes_of(&run_tool("transpose:-1"), c1)[1].key,
        before[1].key - 1
    );
    // Every argument of the command compiles on this song; one that would change nothing is
    // refused as the pane refuses it.
    for tool in crate::assist_commands::TRACK_TOOLS {
        if let Err(e) = try_tool(tool) {
            assert!(e.to_string().contains("changes no"), "{tool}: {e}");
        }
    }
}

#[path = "assist_compile_routing_tests.rs"]
mod routing;

#[path = "assist_compile_arrange_tests.rs"]
mod arrange;
