//! Groups inside groups reach the audio as the members' own controls would: the levels of the
//! groups above add up, an outer mute or solo is the members' own, and a group whose bus plays into
//! the bus of the group above bounces bit for bit like the same routing made by hand, with the
//! delay of a latent insert on the inner bus compensated, whatever the block size or the workers.
atomik_testkit::install_alloc_guard!();

mod common;

use atomik_core::PPQ;
use atomik_dsp::fader_pos_for_db;
use atomik_model::{
    Clip, ClipContent, ClipId, Command, ConsoleCommand, DeviceKey, Document, InsertEffect, Note,
    OutputDest, RackDoc, SongCommand, empty_doc,
};
use atomik_render::default_registry;
use atomik_render::project::ProjectOptions;
use std::num::NonZeroUsize;

fn key(k: &str) -> DeviceKey {
    DeviceKey(k.to_owned())
}

/// Three synth tracks (`lead`, `pad`, `bass`) with a one-bar note each: channels `channel`,
/// `channel-2` and `channel-3`.
fn song() -> Document {
    let registry = default_registry();
    let mut d = Document::new(empty_doc());
    for (k, midi) in [("lead", 72u8), ("pad", 64), ("bass", 36)] {
        let length = 4 * PPQ;
        for c in [
            Command::AddDevice {
                index: usize::MAX,
                type_id: "atomik.poly-synth".into(),
                key: Some(key(k)),
            },
            Command::Song(SongCommand::AddTrack { device: key(k) }),
            Command::Song(SongCommand::AddClip {
                device: key(k),
                lane: 0,
                clip: Clip {
                    id: ClipId(0),
                    start: 0,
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
                    content: ClipContent::Notes(vec![Note::new(0, length, midi, 0.8)].into()),
                },
            }),
        ] {
            d.apply(c.clone(), &registry)
                .unwrap_or_else(|e| panic!("{c:?}: {e}"));
        }
    }
    d.apply(Command::Song(SongCommand::SetSongEnd(4 * PPQ)), &registry)
        .unwrap();
    d
}

fn bounce_with(doc: &RackDoc, block: usize, workers: u16) -> Vec<f32> {
    let options = ProjectOptions {
        host_block: NonZeroUsize::new(block).unwrap(),
        workers,
        loop_count: None,
    };
    common::render_guarded(doc, &default_registry(), &options)
        .unwrap()
        .channels
        .remove(0)
}

fn bounce(doc: &RackDoc) -> Vec<f32> {
    bounce_with(doc, 512, 0)
}

fn apply(d: &mut Document, c: Command) {
    d.apply(c.clone(), &default_registry())
        .unwrap_or_else(|e| panic!("{c:?}: {e}"));
}

fn console(c: ConsoleCommand) -> Command {
    Command::Console(c)
}

fn set(k: &str, param: &str, value: f32) -> Command {
    Command::SetParam {
        key: key(k),
        param: param.into(),
        value,
        merge: None,
    }
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|s| s.to_bits()).collect()
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

fn peak(a: &[f32]) -> f32 {
    a.iter().fold(0.0, |m, s| m.max(s.abs()))
}

/// The song with `Outer` (1) over `channel-3` and `Inner` (2) over `channel` and `channel-2`,
/// Inner inside Outer.
fn nested() -> Document {
    let mut d = song();
    for (name, members) in [
        ("Outer", vec!["channel-3"]),
        ("Inner", vec!["channel", "channel-2"]),
    ] {
        apply(
            &mut d,
            console(ConsoleCommand::CreateVca {
                name: name.into(),
                members: members.into_iter().map(key).collect(),
            }),
        );
    }
    apply(
        &mut d,
        console(ConsoleCommand::SetVcaParent {
            vca: 2,
            parent: Some(1),
        }),
    );
    d
}

fn level(d: &mut Document, vca: u32, db: f32) {
    apply(
        d,
        console(ConsoleCommand::SetVcaLevel {
            vca,
            db,
            merge: None,
        }),
    );
}

#[test]
fn the_levels_of_the_groups_above_add_to_the_members_own_fader() {
    let plain = bounce(song().doc());
    assert!(peak(&plain) > 0.05);
    // Nested at 0 dB is the plain project, bit for bit.
    assert_eq!(bits(&bounce(nested().doc())), bits(&plain));
    // Outer -3 and Inner -3 play the two inner channels at -6 and the bass at -3.
    let mut by_groups = nested();
    level(&mut by_groups, 1, -3.0);
    level(&mut by_groups, 2, -3.0);
    let mut by_faders = song();
    for c in ["channel", "channel-2"] {
        apply(&mut by_faders, set(c, "fader", fader_pos_for_db(-6.0)));
    }
    apply(
        &mut by_faders,
        set("channel-3", "fader", fader_pos_for_db(-3.0)),
    );
    let a = bounce(by_groups.doc());
    let b = bounce(by_faders.doc());
    assert!(
        max_diff(&a, &b) < 1e-4 * peak(&plain),
        "{}",
        max_diff(&a, &b)
    );
    assert!(max_diff(&a, &plain) > 1e-3 * peak(&plain));
}

#[test]
fn an_outer_mute_and_an_outer_solo_are_the_members_own() {
    let mut by_group = nested();
    apply(
        &mut by_group,
        console(ConsoleCommand::SetVcaMute { vca: 1, on: true }),
    );
    let mut by_members = song();
    for c in ["channel", "channel-2", "channel-3"] {
        apply(&mut by_members, set(c, "mute", 1.0));
    }
    assert_eq!(
        bits(&bounce(by_group.doc())),
        bits(&bounce(by_members.doc())),
        "everything inside Outer is muted"
    );
    // Soloing Inner solos its two channels: the bass (in Outer, outside Inner) is silenced.
    let mut by_group = nested();
    apply(
        &mut by_group,
        console(ConsoleCommand::SetVcaSolo { vca: 2, on: true }),
    );
    let mut by_members = song();
    for c in ["channel", "channel-2"] {
        apply(&mut by_members, set(c, "solo", 1.0));
    }
    let a = bounce(by_members.doc());
    assert!(
        max_diff(&a, &bounce(song().doc())) > 1e-3,
        "the solo is heard"
    );
    assert_eq!(bits(&bounce(by_group.doc())), bits(&a));
    // Soloing Outer solos everything inside it, the inner channels included.
    let mut by_group = nested();
    apply(
        &mut by_group,
        console(ConsoleCommand::SetVcaSolo { vca: 1, on: true }),
    );
    let mut by_members = song();
    for c in ["channel", "channel-2", "channel-3"] {
        apply(&mut by_members, set(c, "solo", 1.0));
    }
    assert_eq!(
        bits(&bounce(by_group.doc())),
        bits(&bounce(by_members.doc())),
        "everything is inside Outer"
    );
}

/// A latent effect (the compressor at ratio 1 delays by its lookahead and changes nothing else).
fn add_latent_insert(d: &mut Document, bus: &DeviceKey) {
    apply(
        d,
        Command::AddDevice {
            index: usize::MAX,
            type_id: "atomik.compressor".into(),
            key: Some(key("lat")),
        },
    );
    apply(d, set("lat", "threshold", 0.0));
    apply(d, set("lat", "ratio", 1.0));
    apply(d, set("lat", "lookahead", 5.0));
    apply(
        d,
        console(ConsoleCommand::SetInsert {
            channel: bus.clone(),
            slot: 0,
            effect: Some(InsertEffect::Existing(key("lat"))),
        }),
    );
}

/// The nested project with Inner playing into "In bus" (with a latent insert) and Outer into
/// "Out bus".
fn routed() -> (Document, DeviceKey) {
    let mut by_groups = nested();
    for (vca, name) in [(2, "In bus"), (1, "Out bus")] {
        apply(
            &mut by_groups,
            console(ConsoleCommand::RouteVcaToNewBus {
                vca,
                name: name.into(),
            }),
        );
    }
    let in_bus = by_groups
        .doc()
        .console
        .bus_by_name("In bus")
        .unwrap()
        .bus
        .clone();
    let out_bus = by_groups
        .doc()
        .console
        .bus_by_name("Out bus")
        .unwrap()
        .bus
        .clone();
    add_latent_insert(&mut by_groups, &in_bus);
    (by_groups, out_bus)
}

#[test]
fn a_nested_groups_bus_bounces_like_the_same_routing_made_by_hand() {
    let (by_groups, out_bus) = routed();
    let in_bus = by_groups
        .doc()
        .console
        .bus_by_name("In bus")
        .unwrap()
        .bus
        .clone();
    // By hand: the same buses, the same cables, no groups.
    let mut by_hand = song();
    for name in ["In bus", "Out bus"] {
        apply(
            &mut by_hand,
            console(ConsoleCommand::CreateBus {
                name: name.into(),
                dest: OutputDest::Master,
            }),
        );
    }
    let hand_in = by_hand
        .doc()
        .console
        .bus_by_name("In bus")
        .unwrap()
        .bus
        .clone();
    let hand_out = by_hand
        .doc()
        .console
        .bus_by_name("Out bus")
        .unwrap()
        .bus
        .clone();
    assert_eq!((hand_in.clone(), hand_out.clone()), (in_bus, out_bus));
    for (strip, dest) in [
        ("channel", OutputDest::Bus(hand_in.clone())),
        ("channel-2", OutputDest::Bus(hand_in.clone())),
        ("channel-3", OutputDest::Bus(hand_out.clone())),
    ] {
        apply(
            &mut by_hand,
            console(ConsoleCommand::SetOutput {
                strip: key(strip),
                dest,
            }),
        );
    }
    apply(
        &mut by_hand,
        console(ConsoleCommand::SetOutput {
            strip: hand_in.clone(),
            dest: OutputDest::Bus(hand_out),
        }),
    );
    add_latent_insert(&mut by_hand, &hand_in);
    let a = bounce(by_groups.doc());
    let b = bounce(by_hand.doc());
    assert!(peak(&a) > 0.05, "the song is heard");
    assert_eq!(bits(&a), bits(&b), "a group route is ordinary cables");
    // The latent insert on the inner bus is compensated: the bass in the outer group lines up.
    let (mut uncompensated, _) = routed();
    apply(
        &mut uncompensated,
        console(ConsoleCommand::SetCompensation(false)),
    );
    assert_ne!(
        bits(&bounce(uncompensated.doc())),
        bits(&a),
        "compensation moves the bass by the insert's delay"
    );
    // Block size and workers change nothing.
    for (block, workers) in [(64, 0), (1024, 2)] {
        assert_eq!(
            bits(&bounce_with(by_groups.doc(), block, workers)),
            bits(&a),
            "block {block}, workers {workers}"
        );
    }
}

#[test]
fn a_nested_project_saved_and_loaded_bounces_the_same() {
    let mut d = nested();
    level(&mut d, 1, -2.0);
    level(&mut d, 2, -4.0);
    let a = bounce(d.doc());
    let text = atomik_model::save_project(d.doc());
    let loaded = atomik_model::load_project(&text, &default_registry()).unwrap();
    assert_eq!(bits(&bounce(&loaded)), bits(&a));
}
