//! A device's skin (project format 53): the command, what keeps it, what leaves it alone and the
//! saved field.

mod common;

use atomik_model::{Command, Document, ModelError, SyncOp, empty_doc};
use common::*;

const HW: &str = "hardware";

fn skin(k: &str, skin: &str) -> Command {
    Command::SetSkin {
        key: key(k),
        skin: skin.to_owned(),
    }
}

fn synths(keys: &[&str]) -> (Document, atomik_device_sdk::Registry) {
    let r = registry();
    let mut d = Document::new(empty_doc());
    for (i, k) in keys.iter().enumerate() {
        d.apply(add(i, SYNTH, Some(k)), &r).unwrap();
    }
    (d, r)
}

fn skin_of<'d>(d: &'d Document, k: &str) -> &'d str {
    &d.doc().resolve(&key(k)).unwrap().skin
}

#[test]
fn set_skin_is_a_view_change_and_one_undo_step() {
    let (mut d, r) = synths(&["a"]);
    assert_eq!(skin_of(&d, "a"), "", "a new device is standard");
    let depth = d.undo_depth();
    let ops = d.apply(skin("a", HW), &r).unwrap();
    assert_eq!(ops, [SyncOp::ViewChanged], "nothing for the engine");
    assert_eq!(skin_of(&d, "a"), HW);
    assert_eq!(d.undo_depth(), depth + 1);
    assert_eq!(d.undo_label(), Some("Set Skin"));
    assert_eq!(d.undo().unwrap(), [SyncOp::ViewChanged]);
    assert_eq!(skin_of(&d, "a"), "");
    assert_eq!(d.redo().unwrap(), [SyncOp::ViewChanged]);
    assert_eq!(skin_of(&d, "a"), HW);
}

#[test]
fn setting_the_skin_a_device_has_records_nothing() {
    let (mut d, r) = synths(&["a"]);
    d.apply(skin("a", HW), &r).unwrap();
    d.undo().unwrap();
    let depth = d.undo_depth();
    assert!(d.apply(skin("a", ""), &r).unwrap().is_empty());
    assert_eq!(d.undo_depth(), depth);
    assert!(d.can_redo(), "the redo history stays");
}

#[test]
fn an_unknown_skin_id_is_kept_and_a_bad_text_is_refused() {
    let (mut d, r) = synths(&["a"]);
    d.apply(skin("a", "from-the-future"), &r).unwrap();
    assert_eq!(skin_of(&d, "a"), "from-the-future");
    let long = "x".repeat(33);
    for bad in [" hardware", "a\nb", long.as_str()] {
        let e = d.apply(skin("a", bad), &r).unwrap_err();
        assert!(matches!(e, ModelError::BadScope(_)), "{bad:?}: {e}");
    }
    assert_eq!(skin_of(&d, "a"), "from-the-future");
    assert!(d.apply(skin("nope", HW), &r).is_err());
}

#[test]
fn a_batch_sets_several_skins_in_one_step() {
    let (mut d, r) = synths(&["a", "b"]);
    let depth = d.undo_depth();
    d.apply(Command::Batch(vec![skin("a", HW), skin("b", HW)]), &r)
        .unwrap();
    assert_eq!((skin_of(&d, "a"), skin_of(&d, "b")), (HW, HW));
    assert_eq!(d.undo_depth(), depth + 1);
    d.undo().unwrap();
    assert_eq!((skin_of(&d, "a"), skin_of(&d, "b")), ("", ""));
}
