//! `WorkflowCommand::SortChannels`: sorting the selected channel strips, with their devices in
//! the rack and their tracks in the sequencer, by name, type or track order, in one undo step.

mod common;

use atomik_device_sdk::Registry;
use atomik_model::{
    Command, Document, Frozen, ModelError, OutlineKind, RackSlot, SongCommand, SortKey,
    WorkflowCommand,
};
use common::audio::*;
use common::song::*;
use common::workflow::{keys_of, one_step, rejected, text, wf};
use common::*;
use proptest::prelude::*;

const DRUM_MACHINE: &str = "atomik.drum-machine";

/// Four instruments in this console order (key, name): `k10` "Synth 10", `k2` "synth 2",
/// `bass` "Bass", `lead` "Lead"; their tracks are in the reverse order.
fn four(reg: &Registry) -> Document {
    let mut d = Document::new(legacy_project_doc());
    for (k, n) in [
        ("k10", "Synth 10"),
        ("k2", "synth 2"),
        ("bass", "Bass"),
        ("lead", "Lead"),
    ] {
        d.apply(add(usize::MAX, SYNTH, Some(k)), reg).unwrap();
        d.apply(
            Command::Rename {
                key: key(k),
                name: n.into(),
            },
            reg,
        )
        .unwrap();
    }
    for k in ["lead", "bass", "k2", "k10"] {
        d.apply(add_track(k), reg).unwrap();
    }
    d
}

/// The channel strip of the source `k`.
fn ch(d: &Document, k: &str) -> atomik_model::DeviceKey {
    d.doc().console.channel_of(&key(k)).unwrap().channel.clone()
}

fn strips(d: &Document, sources: &[&str]) -> Vec<atomik_model::DeviceKey> {
    sources.iter().map(|s| ch(d, s)).collect()
}

fn sort(d: &Document, sources: &[&str], key: SortKey) -> Command {
    wf(WorkflowCommand::SortChannels {
        channels: strips(d, sources),
        key,
    })
}

/// The sources of the console strips, in console order.
fn console(d: &Document) -> Vec<String> {
    d.doc()
        .console
        .channels
        .iter()
        .filter_map(|c| c.source.as_ref().map(|s| s.0.clone()))
        .collect()
}

/// The tracks in order.
fn tracks(d: &Document) -> Vec<String> {
    d.doc()
        .song
        .tracks
        .iter()
        .map(|t| t.device.0.clone())
        .collect()
}

/// The devices that are not console devices, in rack order, as `key` + column.
fn rack(d: &Document) -> Vec<String> {
    d.doc()
        .devices
        .iter()
        .filter(|x| !atomik_model::console::is_console_type(&x.type_id))
        .map(|x| format!("{}{}", x.key, x.column))
        .collect()
}

const ALL: [&str; 4] = ["k10", "k2", "bass", "lead"];

#[test]
fn by_name_sorts_strips_devices_and_tracks_in_natural_order_in_one_undo_step() {
    let reg = audio_registry();
    let mut d = four(&reg);
    let c = sort(&d, &ALL, SortKey::Name);
    one_step(&mut d, &reg, c);
    // "synth 2" before "Synth 10", the case ignored.
    assert_eq!(console(&d), ["bass", "lead", "k2", "k10"]);
    assert_eq!(tracks(&d), ["bass", "lead", "k2", "k10"]);
    assert_eq!(rack(&d), ["bass0", "lead0", "k20", "k100"]);
    d.undo().unwrap();
    assert_eq!(console(&d), ALL);
    assert_eq!(tracks(&d), ["lead", "bass", "k2", "k10"]);
}

#[test]
fn by_track_order_makes_the_console_follow_the_sequencer() {
    let reg = audio_registry();
    let mut d = four(&reg);
    let c = sort(&d, &ALL, SortKey::TrackOrder);
    one_step(&mut d, &reg, c);
    assert_eq!(console(&d), ["lead", "bass", "k2", "k10"]);
    assert_eq!(rack(&d), ["lead0", "bass0", "k20", "k100"]);
    // The tracks do not move.
    assert_eq!(tracks(&d), ["lead", "bass", "k2", "k10"]);
}

#[test]
fn by_type_puts_instruments_before_drum_machines_then_sorts_by_name() {
    let reg = audio_registry();
    let mut d = four(&reg);
    d.apply(add(usize::MAX, DRUM_MACHINE, Some("aaa")), &reg)
        .unwrap();
    d.apply(add_track("aaa"), &reg).unwrap();
    let all = ["k10", "aaa", "k2", "bass", "lead"];
    // Console order now: k10 k2 bass lead aaa; the drum machine is called "Drum Machine".
    d.apply(
        Command::Rename {
            key: key("aaa"),
            name: "Aaa".into(),
        },
        &reg,
    )
    .unwrap();
    let c = sort(&d, &all, SortKey::Type);
    one_step(&mut d, &reg, c);
    assert_eq!(console(&d), ["bass", "lead", "k2", "k10", "aaa"]);
    // By name the drum machine is first.
    d.undo().unwrap();
    let c = sort(&d, &all, SortKey::Name);
    one_step(&mut d, &reg, c);
    assert_eq!(console(&d), ["aaa", "bass", "lead", "k2", "k10"]);
}

#[test]
fn the_selected_strips_are_permuted_among_the_places_they_hold() {
    let reg = audio_registry();
    let mut d = four(&reg);
    // k10 (place 0), bass (2) and lead (3) are permuted among those places; k2 (place 1) stays.
    let c = sort(&d, &["k10", "bass", "lead"], SortKey::Name);
    one_step(&mut d, &reg, c);
    assert_eq!(rack(&d), ["bass0", "k20", "lead0", "k100"]);
    assert_eq!(console(&d), ["bass", "k2", "lead", "k10"]);
    // Tracks (lead, bass, k2, k10): places 0, 1 and 3 are permuted, k2 stays.
    assert_eq!(tracks(&d), ["bass", "lead", "k2", "k10"]);
}

#[test]
fn a_device_keeps_the_column_of_the_place_it_takes() {
    let reg = audio_registry();
    let mut d = four(&reg);
    d.apply(
        wf(WorkflowCommand::MoveDevicesToSlot {
            route: false,
            keys: keys_of(&["bass"]),
            slot: RackSlot {
                column: 1,
                index: 0,
            },
        }),
        &reg,
    )
    .unwrap();
    let columns = |d: &Document| -> Vec<u16> { d.doc().devices.iter().map(|x| x.column).collect() };
    let before = columns(&d);
    let c = sort(&d, &["k10", "bass"], SortKey::Name);
    one_step(&mut d, &reg, c);
    assert_eq!(columns(&d), before, "the places keep their columns");
    d.doc().check_columns().unwrap();
    // bass took the place of k10 (column 0), k10 the place of bass (column 1).
    let find = |d: &Document, k: &str| d.doc().device(&key(k)).unwrap().column;
    assert_eq!((find(&d, "bass"), find(&d, "k10")), (0, 1));
}

#[test]
fn tracks_stay_inside_their_folder() {
    let reg = audio_registry();
    let mut d = four(&reg);
    // Folder: lead, bass (tracks 0 and 1); k2 and k10 stay at the top.
    d.apply(
        sc(SongCommand::GroupTracks {
            devices: keys_of(&["lead", "bass"]),
            name: "Folder".into(),
        }),
        &reg,
    )
    .unwrap();
    let outline = |d: &Document| -> Vec<String> {
        let song = &d.doc().song;
        song.outline()
            .into_iter()
            .map(|e| match e.kind {
                OutlineKind::Folder(id) => format!("[{id}"),
                OutlineKind::Track(i) => {
                    format!("{}{}", "  ".repeat(e.depth), song.tracks[i].device)
                }
            })
            .collect()
    };
    assert_eq!(outline(&d), ["[1", "  lead", "  bass", "k2", "k10"]);
    let c = sort(&d, &ALL, SortKey::Name);
    one_step(&mut d, &reg, c);
    // Inside the folder bass before lead; outside k2 before k10; nothing crosses the folder.
    assert_eq!(outline(&d), ["[1", "  bass", "  lead", "k2", "k10"]);
    assert_eq!(console(&d), ["bass", "lead", "k2", "k10"]);
    // One strip of the folder and one outside: the console sorts, the tracks stay.
    d.undo().unwrap();
    let before = outline(&d);
    let c = sort(&d, &["k10", "bass"], SortKey::Name);
    one_step(&mut d, &reg, c);
    assert_eq!(outline(&d), before);
    assert_eq!(console(&d), ["bass", "k2", "k10", "lead"]);
}

#[test]
fn a_strip_with_a_frozen_track_stays_where_it_is() {
    let reg = audio_registry();
    let mut d = four(&reg);
    d.apply(register(1, 480_000), &reg).unwrap();
    d.apply(
        sc(SongCommand::FreezeTrack {
            device: key("k2"),
            frozen: Frozen {
                start: 0,
                length: 2 * BAR,
                audio: audio(1),
                effects: Vec::new(),
                strip: false,
            },
        }),
        &reg,
    )
    .unwrap();
    let c = sort(&d, &ALL, SortKey::Name);
    one_step(&mut d, &reg, c);
    // k2 holds place 1 in the console and in the rack; the others sort around it.
    assert_eq!(console(&d), ["bass", "k2", "lead", "k10"]);
    assert_eq!(rack(&d), ["bass0", "k20", "lead0", "k100"]);
    assert_eq!(tracks(&d), ["bass", "lead", "k2", "k10"]);
}

#[test]
fn refusals_leave_nothing_behind() {
    let reg = audio_registry();
    let mut d = four(&reg);
    // Fewer than two strips.
    let c = sort(&d, &["k10"], SortKey::Name);
    let e = rejected(&mut d, &reg, c);
    assert!(matches!(e, ModelError::BadScope(_)), "{e}");
    // Not a channel.
    let c = wf(WorkflowCommand::SortChannels {
        channels: keys_of(&["k10", "k2"]),
        key: SortKey::Name,
    });
    let e = rejected(&mut d, &reg, c);
    assert!(e.to_string().contains("not a channel"), "{e}");
    // Listed twice.
    let c = wf(WorkflowCommand::SortChannels {
        channels: vec![ch(&d, "k10"), ch(&d, "k10")],
        key: SortKey::Name,
    });
    assert!(rejected(&mut d, &reg, c).to_string().contains("twice"));
    // Already in order: no empty undo step.
    let c = sort(&d, &ALL, SortKey::Name);
    d.apply(c, &reg).unwrap();
    let c = sort(&d, &ALL, SortKey::Name);
    let e = rejected(&mut d, &reg, c);
    assert!(e.to_string().contains("already"), "{e}");
    let c = sort(&d, &["bass", "lead"], SortKey::TrackOrder);
    let e = rejected(&mut d, &reg, c);
    let _ = e;
}

#[test]
fn the_undo_label_names_the_key() {
    let reg = audio_registry();
    let mut d = four(&reg);
    let c = sort(&d, &ALL, SortKey::Type);
    d.apply(c, &reg).unwrap();
    assert_eq!(d.undo_label(), Some("Sort Channels by Type"));
    let _ = text(&d);
}

fn name_strategy() -> impl Strategy<Value = String> {
    "[a-cA-C]{0,2}[0-9]{0,3} ?[a-c]{0,2}"
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn sorting_twice_by_the_same_key_changes_nothing_the_second_time(
        names in proptest::collection::vec(name_strategy(), 3..6),
        picks in proptest::collection::vec(any::<bool>(), 6),
        key_ix in 0usize..3,
        reverse_tracks in any::<bool>(),
    ) {
        let reg = audio_registry();
        let mut d = Document::new(legacy_project_doc());
        let keys: Vec<String> = (0..names.len()).map(|i| format!("s{i}")).collect();
        for (k, n) in keys.iter().zip(&names) {
            d.apply(add(usize::MAX, SYNTH, Some(k)), &reg).unwrap();
            d.apply(Command::Rename { key: key(k), name: n.clone() }, &reg).unwrap();
        }
        let order: Vec<&String> = if reverse_tracks {
            keys.iter().rev().collect()
        } else {
            keys.iter().collect()
        };
        for k in order {
            d.apply(add_track(k), &reg).unwrap();
        }
        let chosen: Vec<&str> = keys
            .iter()
            .zip(&picks)
            .filter(|(_, p)| **p)
            .map(|(k, _)| k.as_str())
            .collect();
        let key = [SortKey::Name, SortKey::Type, SortKey::TrackOrder][key_ix];
        let first = sort(&d, &chosen, key);
        if d.apply(first.clone(), &reg).is_ok() {
            let after = text(&d);
            prop_assert!(d.apply(first, &reg).is_err(), "the second sort must change nothing");
            prop_assert_eq!(text(&d), after);
            d.doc().validate().unwrap();
        }
    }
}
