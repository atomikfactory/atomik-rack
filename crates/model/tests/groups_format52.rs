//! Project format 52: mixer groups inside groups, and more than 64 mixer snapshots. The commands
//! and their undo, the levels, mutes and solos through the levels, the routing of a group's bus
//! into the bus of the group above it, the fields, `"compat": 52` only when one is used, and the
//! refusals.

mod common;

use atomik_device_sdk::Registry;
use atomik_model::{
    Command, ConsoleCommand, DeviceKey, Document, MAX_SNAPSHOTS, MAX_VCA_DEPTH, OutputDest,
    SongCommand, VcaFeed, load_project, output_dest, save_project, vca_lane_key,
};
use common::console_ops::assert_console_invariants;
use common::song::*;
use common::*;
use serde_json::Value;

/// Six synths with tracks (channels `channel` .. `channel-6`) and four groups over them:
/// `Outer` (1, `channel-6`), `Mid` (2, `channel-5`), `Drums` (3, `channel`, `channel-2`) and
/// `Keys` (4, `channel-3`, `channel-4`); none nested yet.
fn project() -> (Document, Registry) {
    let r = console_registry();
    let mut doc = legacy_project_doc();
    doc.output_channels = 8;
    let mut d = Document::new(doc);
    let names = ["a", "b", "c", "d", "e", "f"];
    for (i, k) in names.into_iter().enumerate() {
        d.apply(add(i, SYNTH, Some(k)), &r).unwrap();
    }
    for k in names {
        d.apply(add_track(k), &r).unwrap();
    }
    for (name, members) in [
        ("Outer", vec!["channel-6"]),
        ("Mid", vec!["channel-5"]),
        ("Drums", vec!["channel", "channel-2"]),
        ("Keys", vec!["channel-3", "channel-4"]),
    ] {
        d.apply(
            con(ConsoleCommand::CreateVca {
                name: name.into(),
                members: members.into_iter().map(key).collect(),
            }),
            &r,
        )
        .unwrap();
    }
    (d, r)
}

fn con(c: ConsoleCommand) -> Command {
    Command::Console(c)
}

fn nest(d: &mut Document, r: &Registry, vca: u32, parent: Option<u32>) {
    d.apply(con(ConsoleCommand::SetVcaParent { vca, parent }), r)
        .unwrap();
}

fn refused(d: &mut Document, r: &Registry, c: ConsoleCommand) -> String {
    let before = d.doc().clone();
    let e = d.apply(con(c), r).unwrap_err().to_string();
    assert_eq!(d.doc(), &before, "a refused command changes nothing");
    e
}

fn feed(d: &Document, strip: &str) -> VcaFeed {
    d.doc().console.vca_feed(&key(strip))
}

fn level(d: &mut Document, r: &Registry, vca: u32, db: f32) {
    d.apply(
        con(ConsoleCommand::SetVcaLevel {
            vca,
            db,
            merge: None,
        }),
        r,
    )
    .unwrap();
}

fn text(d: &Document) -> Value {
    serde_json::from_str(&save_project(d.doc())).unwrap()
}

/// Drums (3) inside Mid (2) inside Outer (1).
fn nested() -> (Document, Registry) {
    let (mut d, r) = project();
    nest(&mut d, &r, 2, Some(1));
    nest(&mut d, &r, 3, Some(2));
    (d, r)
}

// ---- The command ---------------------------------------------------------------------------

#[test]
fn nesting_a_group_is_one_undo_step() {
    let (mut d, r) = project();
    let before = d.doc().clone();
    nest(&mut d, &r, 3, Some(1));
    assert_eq!(d.doc().console.vca(3).unwrap().parent, Some(1));
    assert_eq!(d.doc().console.vca_depth(3), 2);
    assert_eq!(d.doc().console.vca_depth(1), 1);
    assert_console_invariants(d.doc());
    d.doc().validate().unwrap();
    let after = d.doc().clone();
    d.undo().unwrap();
    assert_eq!(d.doc(), &before);
    d.redo().unwrap();
    assert_eq!(d.doc(), &after);
    nest(&mut d, &r, 3, None);
    assert_eq!(d.doc().console.vca(3).unwrap().parent, None);
    d.undo().unwrap();
    assert_eq!(d.doc(), &after, "taking it out is one undo step too");
}

#[test]
fn the_groups_inside_a_group_are_found_at_any_depth() {
    let (mut d, r) = nested();
    nest(&mut d, &r, 4, Some(1));
    let c = &d.doc().console;
    assert_eq!(c.vca_descendants(1), [2, 3, 4]);
    assert_eq!(c.vca_descendants(2), [3]);
    assert!(c.vca_descendants(3).is_empty());
    assert_eq!(c.vca_height(1), 2);
    assert_eq!(c.vca_height(3), 0);
    assert_eq!(
        c.vca_chain(3).iter().map(|g| g.id).collect::<Vec<_>>(),
        [3, 2, 1]
    );
    assert_eq!(c.vca_children(1).count(), 2);
    assert!(c.vca_nested(2) && c.vca_nested(4) && c.vca_nested(1));
}

#[test]
fn a_group_cannot_go_inside_itself_or_a_group_inside_it() {
    let (mut d, r) = nested();
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 1,
            parent: Some(1),
        },
    );
    assert!(e.contains("inside itself"), "{e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 1,
            parent: Some(3),
        },
    );
    assert!(e.contains("inside itself"), "{e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 2,
            parent: Some(3),
        },
    );
    assert!(e.contains("inside"), "{e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 3,
            parent: Some(2),
        },
    );
    assert!(e.contains("already"), "no change: {e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 1,
            parent: None,
        },
    );
    assert!(e.contains("not inside"), "no change: {e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 9,
            parent: Some(1),
        },
    );
    assert!(e.contains("no VCA group 9"), "{e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 1,
            parent: Some(9),
        },
    );
    assert!(e.contains("no VCA group 9"), "{e}");
}

#[test]
fn groups_nest_at_most_eight_levels_deep() {
    let (mut d, r) = project();
    for n in 0..8 {
        d.apply(
            con(ConsoleCommand::CreateVca {
                name: format!("G{n}"),
                members: Vec::new(),
            }),
            &r,
        )
        .unwrap();
    }
    // Groups 5..=12 are the new ones: a chain of eight levels.
    for id in 6..=12 {
        nest(&mut d, &r, id, Some(id - 1));
    }
    assert_eq!(MAX_VCA_DEPTH, 8);
    assert_eq!(d.doc().console.vca_depth(12), 8);
    d.doc().validate().unwrap();
    // A ninth level, by a new group under the deepest or by moving a group with levels below it.
    d.apply(
        con(ConsoleCommand::CreateVca {
            name: "Deep".into(),
            members: Vec::new(),
        }),
        &r,
    )
    .unwrap();
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 13,
            parent: Some(12),
        },
    );
    assert!(e.contains("at most 8 levels"), "{e}");
    nest(&mut d, &r, 13, Some(1));
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 5,
            parent: Some(13),
        },
    );
    assert!(e.contains("at most 8 levels"), "{e}");
}

#[test]
fn deleting_a_group_lifts_the_groups_inside_it() {
    let (mut d, r) = nested();
    nest(&mut d, &r, 4, Some(2));
    let before = d.doc().clone();
    d.apply(con(ConsoleCommand::DeleteVca { vca: 2 }), &r)
        .unwrap();
    let c = &d.doc().console;
    assert_eq!(c.vca(3).unwrap().parent, Some(1));
    assert_eq!(c.vca(4).unwrap().parent, Some(1));
    d.doc().validate().unwrap();
    d.undo().unwrap();
    assert_eq!(d.doc(), &before, "one undo step puts the nesting back");
    nest(&mut d, &r, 2, None);
    d.apply(con(ConsoleCommand::DeleteVca { vca: 2 }), &r)
        .unwrap();
    assert_eq!(
        d.doc().console.vca(3).unwrap().parent,
        None,
        "a group at the top lifts them to the top"
    );
}

#[test]
fn a_group_with_a_lane_cannot_be_nested_and_a_nested_group_has_no_lane() {
    let (mut d, r) = project();
    let master = d.doc().console.master.clone().unwrap();
    let add_lane = |d: &mut Document, id: u32| {
        d.apply(
            sc(SongCommand::AddAutomationLane {
                device: master.clone(),
                param: vca_lane_key(id),
            }),
            &r,
        )
    };
    add_lane(&mut d, 3).unwrap();
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 3,
            parent: Some(1),
        },
    );
    assert!(e.contains("automation lane"), "{e}");
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::SetVcaParent {
            vca: 1,
            parent: Some(3),
        },
    );
    assert!(e.contains("automation lane"), "{e}");
    nest(&mut d, &r, 4, Some(1));
    let before = d.doc().clone();
    let e = add_lane(&mut d, 4).unwrap_err().to_string();
    assert!(e.contains("no lane"), "{e}");
    let e = add_lane(&mut d, 1).unwrap_err().to_string();
    assert!(e.contains("no lane"), "{e}");
    assert_eq!(d.doc(), &before);
}

// ---- What the strips play ------------------------------------------------------------------

#[test]
fn a_flat_group_feeds_exactly_what_it_did() {
    let (mut d, r) = project();
    level(&mut d, &r, 3, -4.5);
    d.apply(con(ConsoleCommand::SetVcaMute { vca: 3, on: true }), &r)
        .unwrap();
    let f = feed(&d, "channel");
    assert_eq!(f.db, -4.5);
    assert!(f.mute && !f.solo);
    assert_eq!(feed(&d, "channel-3"), VcaFeed::NONE);
}

#[test]
fn the_levels_of_the_groups_above_add_up() {
    let (mut d, r) = nested();
    level(&mut d, &r, 1, -3.0);
    level(&mut d, &r, 2, -4.0);
    level(&mut d, &r, 3, -5.0);
    assert_eq!(feed(&d, "channel").db, -12.0, "Drums + Mid + Outer");
    assert_eq!(feed(&d, "channel-5").db, -7.0, "Mid + Outer");
    assert_eq!(feed(&d, "channel-6").db, -3.0, "Outer alone");
    assert_eq!(feed(&d, "channel-3").db, 0.0, "not in a group");
    // The sum stops at the top of the range, and a group that is off silences all inside it.
    level(&mut d, &r, 1, 12.0);
    level(&mut d, &r, 2, 12.0);
    level(&mut d, &r, 3, 12.0);
    assert_eq!(feed(&d, "channel").db, 12.0);
    level(&mut d, &r, 1, -60.0);
    level(&mut d, &r, 3, 12.0);
    assert_eq!(feed(&d, "channel").db, -60.0, "off above is off below");
    assert_eq!(feed(&d, "channel-5").db, -60.0);
    // The effective level shown for a member adds the same way.
    level(&mut d, &r, 1, -6.0);
    level(&mut d, &r, 2, 0.0);
    level(&mut d, &r, 3, -6.0);
    let db = d.doc().effective_fader_db(&key("channel"), &r).unwrap();
    let own = d.doc().effective_fader_db(&key("channel-3"), &r).unwrap();
    assert!((db - (own - 12.0)).abs() < 1e-3, "{db} vs {own}");
}

#[test]
fn mute_and_solo_pass_through_the_levels() {
    let (mut d, r) = nested();
    d.apply(con(ConsoleCommand::SetVcaMute { vca: 1, on: true }), &r)
        .unwrap();
    assert!(feed(&d, "channel").mute, "Outer mutes what is in Drums");
    assert!(feed(&d, "channel-5").mute);
    assert!(!feed(&d, "channel-3").mute);
    d.apply(con(ConsoleCommand::SetVcaMute { vca: 1, on: false }), &r)
        .unwrap();
    d.apply(con(ConsoleCommand::SetVcaMute { vca: 3, on: true }), &r)
        .unwrap();
    assert!(feed(&d, "channel").mute);
    assert!(
        !feed(&d, "channel-5").mute,
        "a group does not mute the one above"
    );
    // Soloing the outer group solos everything inside it: the strips outside it are silenced.
    d.apply(con(ConsoleCommand::SetVcaMute { vca: 3, on: false }), &r)
        .unwrap();
    d.apply(con(ConsoleCommand::SetVcaSolo { vca: 2, on: true }), &r)
        .unwrap();
    assert!(feed(&d, "channel").solo && feed(&d, "channel-5").solo);
    assert!(!feed(&d, "channel-6").solo, "the group above is not soloed");
    let silenced: Vec<(DeviceKey, bool)> = d.doc().solo_silence(&r);
    let silent = |k: &str| silenced.iter().find(|(s, _)| *s == key(k)).unwrap().1;
    assert!(!silent("channel") && !silent("channel-2") && !silent("channel-5"));
    assert!(silent("channel-3") && silent("channel-4") && silent("channel-6"));
}

#[test]
fn the_engine_feed_of_a_nested_strip_is_the_sum() {
    let (mut d, r) = nested();
    level(&mut d, &r, 1, -2.0);
    level(&mut d, &r, 3, -3.0);
    let feeds = d.doc().vca_feeds();
    let of = |k: &str| feeds.iter().find(|(s, _)| *s == key(k)).unwrap().1;
    assert_eq!(of("channel").db, -5.0);
    assert_eq!(of("channel-2").db, -5.0);
    assert_eq!(of("channel-5").db, -2.0);
    assert_eq!(of("channel-3"), VcaFeed::NONE);
}

// ---- Routing -------------------------------------------------------------------------------

fn route_new(d: &mut Document, r: &Registry, vca: u32, name: &str) {
    d.apply(
        con(ConsoleCommand::RouteVcaToNewBus {
            vca,
            name: name.into(),
        }),
        r,
    )
    .unwrap();
}

fn bus_of(d: &Document, name: &str) -> DeviceKey {
    d.doc().console.bus_by_name(name).unwrap().bus.clone()
}

fn dest(d: &Document, strip: &DeviceKey) -> OutputDest {
    output_dest(d.doc(), strip)
}

#[test]
fn a_nested_groups_bus_plays_into_the_bus_of_the_group_above() {
    let (mut d, r) = project();
    // Drums inside Outer; both play into buses.
    nest(&mut d, &r, 3, Some(1));
    route_new(&mut d, &r, 3, "Drum bus");
    route_new(&mut d, &r, 1, "All bus");
    let (drum, all) = (bus_of(&d, "Drum bus"), bus_of(&d, "All bus"));
    assert_eq!(dest(&d, &key("channel")), OutputDest::Bus(drum.clone()));
    assert_eq!(
        dest(&d, &drum),
        OutputDest::Bus(all.clone()),
        "the inner bus feeds the outer one"
    );
    assert_eq!(dest(&d, &key("channel-6")), OutputDest::Bus(all.clone()));
    assert_eq!(dest(&d, &key("channel-3")), OutputDest::Master);
    assert!(d.doc().console.vca(1).unwrap().routed.contains(&drum));
    assert_console_invariants(d.doc());
    d.doc().validate().unwrap();
    // The routing survives a save and a load.
    let again = load_project(&save_project(d.doc()), &r).unwrap();
    assert_eq!(&again, d.doc());
    // Taking Drums out of Outer sends its bus back to the master, in the same step.
    let before = d.doc().clone();
    nest(&mut d, &r, 3, None);
    assert_eq!(dest(&d, &drum), OutputDest::Master);
    assert_eq!(dest(&d, &key("channel")), OutputDest::Bus(drum.clone()));
    assert!(!d.doc().console.vca(1).unwrap().routed.contains(&drum));
    d.undo().unwrap();
    assert_eq!(d.doc(), &before);
}

#[test]
fn a_nested_group_without_a_bus_plays_into_the_bus_of_the_group_above() {
    let (mut d, r) = project();
    route_new(&mut d, &r, 1, "All bus");
    let all = bus_of(&d, "All bus");
    assert_eq!(dest(&d, &key("channel")), OutputDest::Master);
    nest(&mut d, &r, 3, Some(1));
    assert_eq!(
        dest(&d, &key("channel")),
        OutputDest::Bus(all.clone()),
        "its members go where the group above plays"
    );
    assert_eq!(dest(&d, &key("channel-2")), OutputDest::Bus(all.clone()));
    // Three levels: Drums in Mid in Outer.
    nest(&mut d, &r, 2, Some(1));
    nest(&mut d, &r, 3, Some(2));
    assert_eq!(dest(&d, &key("channel")), OutputDest::Bus(all.clone()));
    assert_eq!(dest(&d, &key("channel-5")), OutputDest::Bus(all.clone()));
    d.doc().validate().unwrap();
    nest(&mut d, &r, 3, None);
    assert_eq!(dest(&d, &key("channel")), OutputDest::Master);
    assert_eq!(dest(&d, &key("channel-5")), OutputDest::Bus(all));
}

// ---- The file ------------------------------------------------------------------------------

#[test]
fn a_nested_group_is_saved_with_its_parent_and_says_compat_52() {
    let (d, r) = nested();
    let t = text(&d);
    assert_eq!(t["version"], 52);
    assert_eq!(t["compat"], 52, "an older version refuses it");
    let vcas = t["console"]["vcas"].as_array().unwrap();
    assert!(vcas[0].get("parent").is_none());
    assert_eq!(vcas[1]["parent"], 1);
    assert_eq!(vcas[2]["parent"], 2);
    let again = load_project(&save_project(d.doc()), &r).unwrap();
    assert_eq!(&again, d.doc());
    assert_eq!(save_project(&again), save_project(d.doc()));
}

#[test]
fn a_project_without_nesting_says_nothing_of_format_52() {
    let (d, r) = project();
    let s = save_project(d.doc());
    assert!(!s.contains("\"parent\""), "no group is nested");
    let t: Value = serde_json::from_str(&s).unwrap();
    assert_ne!(t["compat"], 52);
    assert!(t["compat"].is_null() || t["compat"].as_u64().unwrap() < 52);
    // It reads in a version 51 reader's terms: the version line is all that differs.
    let v51 = s.replacen("\"version\": 52", "\"version\": 51", 1);
    assert_eq!(&load_project(&v51, &r).unwrap(), d.doc());
}

#[test]
fn a_reader_before_52_refuses_a_nested_project() {
    let (d, r) = nested();
    let s = save_project(d.doc());
    // A later version than this one reading the file is a reader that knows more; one of 51
    // sees `"compat": 52` above its own version and refuses (the reader here is 52, so the
    // refusal is shown with the numbers moved up one).
    let ahead = s
        .replacen("\"version\": 52", "\"version\": 53", 1)
        .replacen("\"compat\": 52", "\"compat\": 53", 1);
    let e = load_project(&ahead, &r).unwrap_err().to_string();
    assert!(e.contains("needs a reader of version 53"), "{e}");
}

#[test]
fn a_hand_edited_parent_is_refused_with_its_path() {
    let (d, r) = nested();
    let s = save_project(d.doc());
    for (from, to, wanted) in [
        ("\"parent\": 1", "\"parent\": 9", "no VCA group 9"),
        ("\"parent\": 1", "\"parent\": 0", "count from 1"),
        ("\"parent\": 1", "\"parent\": 3", "never in a loop"),
    ] {
        let bad = s.replacen(from, to, 1);
        let e = load_project(&bad, &r).unwrap_err().to_string();
        assert!(e.contains("parent"), "{e}");
        assert!(e.contains(wanted), "{e} should say {wanted}");
    }
}

// ---- Snapshots past 64 ---------------------------------------------------------------------

fn store(d: &mut Document, r: &Registry, name: &str) {
    d.apply(con(ConsoleCommand::StoreSnapshot { name: name.into() }), r)
        .unwrap();
}

#[test]
fn a_console_holds_two_hundred_and_fifty_six_snapshots() {
    assert_eq!(MAX_SNAPSHOTS, 256);
    let (mut d, r) = project();
    for i in 0..64 {
        store(&mut d, &r, &format!("S{i}"));
    }
    // Sixty-four is a format 51 project: it says nothing of 52.
    let t = text(&d);
    assert!(t["compat"].is_null() || t["compat"].as_u64().unwrap() < 52);
    for i in 64..MAX_SNAPSHOTS {
        store(&mut d, &r, &format!("S{i}"));
    }
    let e = refused(
        &mut d,
        &r,
        ConsoleCommand::StoreSnapshot {
            name: "one more".into(),
        },
    );
    assert!(e.contains("at most 256"), "{e}");
    let t = text(&d);
    assert_eq!(t["compat"], 52, "an older version refuses more than 64");
    assert_eq!(t["console"]["snapshots"].as_array().unwrap().len(), 256);
    let again = load_project(&save_project(d.doc()), &r).unwrap();
    assert_eq!(again.console.snapshots.len(), 256);
    assert_eq!(&again, d.doc());
    // More than the cap in a file is refused.
    let mut v = text(&d);
    let extra = v["console"]["snapshots"][0].clone();
    let mut extra = extra;
    extra["id"] = serde_json::json!(9000);
    extra["name"] = serde_json::json!("extra");
    v["console"]["snapshots"]
        .as_array_mut()
        .unwrap()
        .push(extra);
    let e = load_project(&v.to_string(), &r).unwrap_err().to_string();
    assert!(e.contains("at most 256 snapshots"), "{e}");
}

#[test]
fn a_snapshot_past_sixty_four_is_recalled_by_its_id() {
    let (mut d, r) = project();
    for i in 0..70 {
        store(&mut d, &r, &format!("S{i}"));
    }
    assert!(d.doc().console.snapshot(70).is_some());
    d.apply(set_param("channel", "fader", 0.3), &r).unwrap();
    d.apply(con(ConsoleCommand::UpdateSnapshot { id: 70 }), &r)
        .unwrap();
    d.apply(set_param("channel", "fader", 0.9), &r).unwrap();
    d.apply(
        con(ConsoleCommand::RecallSnapshot {
            id: 70,
            scope: atomik_model::SnapshotScope::ALL,
        }),
        &r,
    )
    .unwrap();
    let fader = d.doc().param_value(&key("channel"), "fader", &r).unwrap();
    assert!((fader - 0.3).abs() < 1e-6, "{fader}");
}
