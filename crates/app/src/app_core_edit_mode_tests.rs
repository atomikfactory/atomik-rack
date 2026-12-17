//! The edit mode argument of `AppCore::apply_command_as`: each mode reaches its stage and none
//! outlives its command.

use super::*;
use crate::sink::RecordingSink;
use atomik_model::empty_doc;

const SYNTH: &str = "atomik.poly-synth";
const CUTOFF: &str = "filter.cutoff";

fn key() -> DeviceKey {
    DeviceKey("s".to_string())
}

fn core() -> AppCore<RecordingSink> {
    let mut c = AppCore::with_registry(RecordingSink::new(), default_registry(), empty_doc(), None);
    c.apply_command(Command::AddDevice {
        index: usize::MAX,
        type_id: SYNTH.to_string(),
        key: Some(key()),
    })
    .unwrap();
    c
}

fn set_cutoff(value: f32) -> Command {
    Command::SetParam {
        key: key(),
        param: CUTOFF.to_string(),
        value,
        merge: None,
    }
}

#[test]
fn normal_edits_each_make_an_undo_step() {
    let mut c = core();
    let depth = c.document.undo_depth();
    c.apply_command(set_cutoff(1000.0)).unwrap();
    c.apply_command_as(set_cutoff(2000.0), EditMode::NORMAL)
        .unwrap();
    assert_eq!(c.document.undo_depth(), depth + 2);
}

#[test]
fn join_folds_into_the_step_before_and_does_not_stick() {
    let mut c = core();
    let depth = c.document.undo_depth();
    c.apply_command(set_cutoff(1000.0)).unwrap();
    c.apply_command_as(set_cutoff(2000.0), EditMode::JOIN)
        .unwrap();
    assert_eq!(c.document.undo_depth(), depth + 1, "the join added no step");
    // The next plain edit is a step of its own again.
    c.apply_command(set_cutoff(3000.0)).unwrap();
    assert_eq!(c.document.undo_depth(), depth + 2);
    // One undo takes back the plain edit, the next both the first and its follow-up.
    c.undo();
    assert_eq!(cutoff(&c), 2000);
    c.undo();
    assert_ne!(cutoff(&c), 2000);
}

#[test]
fn trial_steps_leave_no_undo_entry() {
    let mut c = core();
    let depth = c.document.undo_depth();
    c.apply_command_as(set_cutoff(1500.0), EditMode::TRIAL)
        .unwrap();
    assert!(c.document.in_trial());
    assert_eq!(
        c.document.undo_depth(),
        depth,
        "a trial step is no undo entry"
    );
    // Cancelling the trial restores the song.
    assert!(c.document.cancel_trial().is_ok());
    assert!(!c.document.in_trial());
    assert_eq!(c.document.undo_depth(), depth);
}

#[test]
fn proposal_step_is_a_trial_step() {
    let mut c = core();
    let depth = c.document.undo_depth();
    c.apply_command_as(set_cutoff(1500.0), EditMode::PROPOSAL_STEP)
        .unwrap();
    assert!(c.document.in_trial());
    assert_eq!(c.document.undo_depth(), depth);
}

fn cutoff(c: &AppCore<RecordingSink>) -> i32 {
    c.doc()
        .device(&key())
        .unwrap()
        .params
        .get(CUTOFF)
        .copied()
        .map_or(-1, |v| v.round() as i32)
}
