//! The routing ops: returns and sends, buses, sidechains, cables.

use super::*;
use crate::console::{OutputDest, output_dest};
use crate::{INTERFACE_KEY, SocketRef};
use std::collections::BTreeMap;

const REVERB: &str = "atomik.space-reverb";
const COMPRESSOR: &str = "atomik.compressor";

fn channel_key(d: &Document, track: usize) -> DeviceKey {
    let t = d.doc().song.tracks[track].device.clone();
    d.doc().console.channel_of(&t).unwrap().channel.clone()
}

fn dev(a: &AliasMap, k: &DeviceKey) -> String {
    a.device_alias(k).expect("the device has an alias")
}

fn params(d: &Document, k: &DeviceKey) -> BTreeMap<String, f32> {
    d.doc().device(k).unwrap().params.clone()
}

fn device_ref(refs: &RefTable, name: &str) -> DeviceKey {
    match refs[name].clone() {
        RefTarget::Device(k) => k,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_return_effect_and_two_sends_to_it_by_ref() {
    let (d, c, refs) = ok(json!([
        {"op": "add_return", "type_id": REVERB, "name": "Room", "ref": "$R"},
        {"op": "set_mix", "track": "t1", "send": {"to": "$R", "level_db": -12}},
        {"op": "set_mix", "track": "t2", "send": {"to": "$R", "level_db": -12}}
    ]));
    let r = device_ref(&refs, "$R");
    assert_eq!(d.doc().console.returns[0].as_ref(), Some(&r));
    assert_eq!(d.doc().device(&r).unwrap().name, "Room");
    for t in 0..2 {
        let p = params(&d, &channel_key(&d, t));
        assert_eq!((p["send1.level"], p["send1.on"]), (-12.0, 1.0));
    }
    assert!(c.touches.devices.contains(&r));
    assert!(!c.destructive);
}

#[test]
fn a_send_names_its_return_one_way_and_it_must_be_a_return() {
    let e = fails(json!([{"op": "set_mix", "track": "t1", "send": {"level_db": -6}}]));
    assert!(e.contains("exactly one of `slot` or `to`"), "{e}");
    let both = json!([{"op": "set_mix", "track": "t1",
        "send": {"slot": 1, "to": "$R", "level_db": -6}}]);
    assert!(fails(both).contains("exactly one"));
    // An effect on a track's insert chain is not a return.
    let e = fails(json!([
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t1", "ref": "$C"},
        {"op": "set_mix", "track": "t2", "send": {"to": "$C", "level_db": -6}}
    ]));
    assert!(e.contains("not on a send return"), "{e}");
}

#[test]
fn a_return_needs_a_built_in_effect_and_a_free_slot() {
    let e = fails(json!([{"op": "add_return", "type_id": SYNTH}]));
    assert!(e.contains("not a built-in effect"), "{e}");
    let e = fails(json!([{"op": "add_return", "type_id": "no.such"}]));
    assert!(e.contains("not a device type"), "{e}");
    let ops: Vec<Value> = (0..9)
        .map(|_| json!({"op": "add_return", "type_id": REVERB}))
        .collect();
    let e = fails(Value::Array(ops));
    assert!(
        e.contains("op 9 (add_return)") && e.contains("all 8 send returns"),
        "{e}"
    );
}

#[test]
fn a_bus_takes_tracks_and_a_track_can_move_to_it_and_back() {
    let (d, _, refs) = ok(json!([
        {"op": "create_bus", "name": "Drums", "tracks": ["t1", "t2"], "ref": "$B"}
    ]));
    let bus = device_ref(&refs, "$B");
    assert!(d.doc().console.bus_index(&bus).is_some());
    for t in 0..2 {
        assert_eq!(
            output_dest(d.doc(), &channel_key(&d, t)),
            OutputDest::Bus(bus.clone())
        );
    }
    // An empty bus, a track into it, a bus over it, then the track back to the master.
    let (d, _, _) = ok(json!([
        {"op": "create_bus", "name": "Verb bus", "ref": "$B"},
        {"op": "route_to_bus", "strip": "t1", "bus": "$B"},
        {"op": "create_bus", "name": "Sub", "tracks": ["$B"], "ref": "$S"},
        {"op": "route_to_bus", "strip": "t1", "bus": "master"}
    ]));
    assert_eq!(
        output_dest(d.doc(), &channel_key(&d, 0)),
        OutputDest::Master
    );
    assert_eq!(d.doc().console.buses.len(), 2);
}

#[test]
fn bus_mistakes_come_back_as_sentences() {
    let e = fails(json!([{"op": "create_bus", "name": "  "}]));
    assert!(e.contains("bus name is empty"), "{e}");
    let e = fails(json!([
        {"op": "create_bus", "name": "A"},
        {"op": "create_bus", "name": "a"}
    ]));
    assert!(e.contains("already called"), "{e}");
    let e = fails(json!([{"op": "create_bus", "name": "A", "tracks": ["t1", "t1"]}]));
    assert!(e.contains("listed twice"), "{e}");
    let e = fails(json!([{"op": "route_to_bus", "strip": "t1", "bus": "master"}]));
    assert!(e.contains("already plays into"), "{e}");
    let e = fails(json!([{"op": "route_to_bus", "strip": "t1", "bus": "t2"}]));
    assert!(e.contains("not a bus"), "{e}");
    // A bus cannot play into the bus that plays into it.
    let e = fails(json!([
        {"op": "create_bus", "name": "A", "ref": "$A"},
        {"op": "create_bus", "name": "B", "tracks": ["$A"], "ref": "$B"},
        {"op": "route_to_bus", "strip": "$A", "bus": "$B"}
    ]));
    assert!(e.contains("op 3 (route_to_bus)"), "{e}");
    let e = fails(json!([
        {"op": "create_bus", "name": "A", "ref": "$A"},
        {"op": "create_bus", "name": "B", "tracks": ["$A"], "ref": "$B"},
        {"op": "route_to_bus", "strip": "$B", "bus": "$A"}
    ]));
    assert!(e.contains("op 3 (route_to_bus)"), "{e}");
}

#[test]
fn a_compressor_is_keyed_from_a_track() {
    let (d, c, refs) = ok(json!([
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t2", "ref": "$C"},
        {"op": "sidechain", "effect": "$C", "source": "t1"}
    ]));
    let comp = device_ref(&refs, "$C");
    let source = channel_key(&d, 0);
    for side in ["l", "r"] {
        assert!(d.doc().cables.iter().any(|c| {
            c.from.device == source
                && c.from.socket == format!("out_{side}")
                && c.to.device == comp
                && c.to.socket == format!("sc_in_{side}")
        }));
    }
    assert_eq!(params(&d, &comp)["sc_enable"], 1.0);
    assert!(!c.destructive);
    // The tap before the fader.
    let (d, _, refs) = ok(json!([
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t2", "ref": "$C"},
        {"op": "sidechain", "effect": "$C", "source": "t1", "pre_fader": true}
    ]));
    let comp = device_ref(&refs, "$C");
    assert!(d.doc().cables.iter().any(|c| c.to.device == comp
        && c.to.socket == "sc_in_l"
        && c.from.socket == "parallel_out_l"));
}

#[test]
fn a_sidechain_refuses_what_it_cannot_do() {
    let e = fails(json!([
        {"op": "add_device", "type_id": "atomik.eq", "track": "t2", "ref": "$E"},
        {"op": "sidechain", "effect": "$E", "source": "t1"}
    ]));
    assert!(e.contains("no sidechain input"), "{e}");
    // A track cannot key its own compressor: the key would loop back.
    let e = fails(json!([
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t1", "ref": "$C"},
        {"op": "sidechain", "effect": "$C", "source": "t1"}
    ]));
    assert!(e.contains("loop back"), "{e}");
    // Already keyed.
    let e = fails(json!([
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t2", "ref": "$C"},
        {"op": "sidechain", "effect": "$C", "source": "t1"},
        {"op": "sidechain", "effect": "$C", "source": "t1"}
    ]));
    assert!(e.contains("already has a sidechain source"), "{e}");
}

/// The cable into the interface: the alias of its source, the source's socket, the interface
/// socket.
fn interface_cable(d: &Document, a: &AliasMap) -> (String, String, String) {
    let c = d
        .doc()
        .cables
        .iter()
        .find(|c| c.to.device.0 == INTERFACE_KEY)
        .expect("the master plays into the interface");
    (
        dev(a, &c.from.device),
        c.from.socket.clone(),
        c.to.socket.clone(),
    )
}

#[test]
fn cutting_a_cable_the_song_had_is_destructive() {
    let (d, a) = fixture();
    let (from_dev, from_port, to_port) = interface_cable(&d, &a);
    let cut = json!({"op": "disconnect", "to": {"device": "interface", "port": to_port},
        "from": {"device": from_dev, "port": from_port}});
    let join = json!({"op": "connect", "from": {"device": from_dev, "port": from_port},
        "to": {"device": "interface", "port": to_port}});
    let (after, c, _) = run_with(&d, &a, &NoDrafts, json!([cut.clone()])).unwrap();
    assert!(c.destructive);
    assert_eq!(after.doc().cables.len() + 1, d.doc().cables.len());
    // Cut and made again: the cut was still of the user's cable.
    let (again, c, _) = run_with(&d, &a, &NoDrafts, json!([cut, join])).unwrap();
    assert!(c.destructive);
    assert_eq!(again.doc().cables, d.doc().cables);
}

#[test]
fn cutting_the_proposals_own_cable_is_not_destructive() {
    let (mut d, a) = fixture();
    // The second interface output is free (the user took its cable out before the proposal).
    let free = Command::Disconnect {
        to: SocketRef {
            device: DeviceKey(INTERFACE_KEY.to_owned()),
            socket: "out_2".to_owned(),
        },
    };
    d.apply(free, &default_registry()).unwrap();
    let master = dev(&a, d.doc().console.master.as_ref().unwrap());
    let ops = json!([
        {"op": "connect", "from": {"device": master, "port": "main_l"},
         "to": {"device": "interface", "port": "out_2"}},
        {"op": "disconnect", "to": {"device": "interface", "port": "out_2"}}
    ]);
    let (after, c, _) = run_with(&d, &a, &NoDrafts, ops).unwrap();
    assert!(!c.destructive);
    assert_eq!(after.doc().cables, d.doc().cables);
}

#[test]
fn connect_and_disconnect_explain_their_refusals_without_keys() {
    let (d, a) = fixture();
    let master = dev(&a, d.doc().console.master.as_ref().unwrap());
    let run = |ops: Value| match run_with(&d, &a, &NoDrafts, ops) {
        Ok(_) => panic!("expected a refusal"),
        Err(e) => e.to_string(),
    };
    let e = run(json!([{"op": "connect",
        "from": {"device": master, "port": "nope"},
        "to": {"device": "interface", "port": "out_2"}}]));
    assert!(
        e.contains("has no socket `nope`") && e.contains("bus_l"),
        "{e}"
    );
    let e = run(json!([{"op": "connect",
        "from": {"device": master, "port": "main_l"},
        "to": {"device": "interface", "port": "out_99"}}]));
    assert!(e.contains("the interface has no socket"), "{e}");
    // An input as the source.
    let e = run(json!([{"op": "connect",
        "from": {"device": "interface", "port": "out_2"},
        "to": {"device": master, "port": "bus_l"}}]));
    assert!(e.contains("is an input"), "{e}");
    let key = d.doc().console.master.as_ref().unwrap().0.clone();
    assert!(!e.contains(&key), "no device keys: {e}");
    // Nothing plugged in, and the wrong end named.
    let e = run(json!([{"op": "disconnect",
        "to": {"device": "interface", "port": "out_9"}}]));
    assert!(
        e.contains("not connected") || e.contains("no socket"),
        "{e}"
    );
    let e = run(json!([{"op": "disconnect", "to": {"device": master, "port": "main_l"}}]));
    assert!(e.contains("is an output"), "{e}");
    // A summing input has many cables: refuse to cut them all.
    let e = run(json!([{"op": "disconnect", "to": {"device": master, "port": "bus_l"}}]));
    assert!(e.contains("summing input"), "{e}");
    // A cable that is already there, and an expected source that is not the real one.
    let (from_dev, from_port, to_port) = interface_cable(&d, &a);
    let e = run(json!([{"op": "connect",
        "from": {"device": from_dev, "port": from_port},
        "to": {"device": "interface", "port": to_port}}]));
    assert!(e.contains("already connected"), "{e}");
    let other = if from_port == "main_l" {
        "main_r"
    } else {
        "main_l"
    };
    let e = run(json!([{"op": "disconnect",
        "to": {"device": "interface", "port": to_port},
        "from": {"device": from_dev, "port": other}}]));
    assert!(e.contains("is fed from"), "{e}");
}

#[test]
fn routing_ops_compile_the_same_every_time() {
    let ops = json!([
        {"op": "add_return", "type_id": REVERB, "ref": "$R"},
        {"op": "create_bus", "name": "Drums", "tracks": ["t1", "t2"], "ref": "$B"},
        {"op": "set_mix", "track": "t1", "send": {"to": "$R", "level_db": -12}},
        {"op": "add_device", "type_id": COMPRESSOR, "track": "t2", "ref": "$C"},
        {"op": "sidechain", "effect": "$C", "source": "t1"}
    ]);
    let (d, a) = fixture();
    let one = run_with(&d, &a, &NoDrafts, ops.clone()).unwrap().1;
    let two = run_with(&d, &a, &NoDrafts, ops).unwrap().1;
    assert_eq!(one, two);
}
