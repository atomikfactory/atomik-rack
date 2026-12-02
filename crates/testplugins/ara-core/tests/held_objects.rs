//! What an editor renderer holds: regions or sequences, never both, each held once, given back
//! before or after the object is destroyed. Misuse is recorded and reaches the host's assert
//! function; correct use raises nothing.

mod support;

use atomik_ara_api::*;
use atomik_test_ara_core::{Flavor, take_violations};
use support::{ASSERTS, Session, bind, serial, signal};

const ALL: i32 = kARAPlaybackRendererRole | kARAEditorRendererRole | kARAEditorViewRole;
const INVALID_STATE: i32 = kARAAssertInvalidState;

/// The violations since the last call: exactly `categories`, the same ones reaching the host.
fn expect(step: &str, categories: &[i32]) {
    let v = take_violations();
    let asserts: Vec<(i32, String)> = std::mem::take(&mut *ASSERTS.lock().unwrap());
    let got: Vec<i32> = v.iter().map(|x| x.category).collect();
    assert_eq!(got, categories, "{step}: {v:?}");
    let told: Vec<i32> = asserts.iter().map(|a| a.0).collect();
    assert_eq!(told, categories, "{step}: the host was told differently");
}

/// A context, two sequences and a region on the first.
fn two_sequences() -> (
    Session,
    ARARegionSequenceRef,
    ARARegionSequenceRef,
    ARAPlaybackRegionRef,
) {
    let s = Session::open(Flavor::Normal, "held");
    let (q1, q2, r) = s.edit(|s| {
        let c = s.context(1, "song");
        let q1 = s.sequence(2, "one", c);
        let q2 = s.sequence(3, "two", c);
        let src = s.source(4, "src", signal(1_000, 1, 1), 48_000.0, false);
        let m = s.modification(5, "mod", src);
        let r = s.region(6, m, q1, 0.0, 0.01, 0.0);
        (q1, q2, r)
    });
    assert!(take_violations().is_empty());
    (s, q1, q2, r)
}

#[test]
fn an_editor_renderer_gives_regions_back_and_refuses_what_it_does_not_hold() {
    let _g = serial();
    let (s, _, _, r) = two_sequences();
    let e = bind(&s, ALL, kARAEditorRendererRole);
    e.editor_add_region(r);
    expect("a region added", &[]);
    e.editor_remove_region(r);
    expect("a region given back", &[]);
    e.editor_remove_region(r);
    expect("a region given back twice", &[INVALID_STATE]);
}

#[test]
fn an_editor_renderer_holds_sequences_once_and_not_next_to_regions() {
    let _g = serial();
    let (s, q1, q2, r) = two_sequences();
    let e = bind(&s, ALL, kARAEditorRendererRole);
    e.editor_add_sequence(q1);
    e.editor_add_sequence(q2);
    expect("two sequences", &[]);
    e.editor_add_sequence(q1);
    expect("the same sequence twice", &[INVALID_STATE]);
    e.editor_add_region(r);
    expect("a region next to sequences", &[INVALID_STATE]);
    e.editor_remove_sequence(q1);
    expect("a sequence given back", &[]);
    e.editor_remove_sequence(q1);
    expect("a sequence given back twice", &[INVALID_STATE]);
}

#[test]
fn an_object_destroyed_while_held_is_let_go_of_without_a_complaint() {
    let _g = serial();
    let (s, q1, q2, r) = two_sequences();
    // A playback renderer that holds a region whose host destroys it first.
    let p = bind(&s, ALL, kARAPlaybackRendererRole);
    p.add_region(r);
    let e = bind(&s, ALL, kARAEditorRendererRole);
    e.editor_add_sequence(q2);
    s.edit(|s| {
        support::ctl!(s, destroyPlaybackRegion(r));
        support::ctl!(s, destroyRegionSequence(q2));
    });
    expect("objects destroyed while held", &[]);
    // What was let go of is not held any more.
    e.editor_remove_sequence(q2);
    expect("a destroyed sequence given back", &[INVALID_STATE]);
    let _ = q1;
}
