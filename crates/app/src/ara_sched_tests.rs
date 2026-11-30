//! The render scheduler (see `ara_sched.rs`), with the time moved by hand.

#![allow(clippy::single_range_in_vec_init)]

use super::*;

fn edit(id: u64) -> AraEditId {
    AraEditId(id)
}

fn view(id: u64, generation: u64, clips: &[(u64, Range<u64>)], valid: &[Range<u64>]) -> EditView {
    EditView {
        edit: edit(id),
        generation,
        clips: clips
            .iter()
            .map(|(c, span)| ClipSpan {
                clip: ClipId(*c),
                span: span.clone(),
            })
            .collect(),
        valid: valid.to_vec(),
        focus: None,
    }
}

fn trigger(id: u64, at: f64) -> Trigger {
    Trigger {
        edit: edit(id),
        range: None,
        at,
    }
}

fn ranges(plan: &Plan) -> Vec<(u64, u64, Range<u64>)> {
    plan.start
        .iter()
        .map(|j| (j.edit.0, j.clip.0, j.range.clone()))
        .collect()
}

#[test]
fn twenty_triggers_inside_a_hundred_milliseconds_start_one_job_after_the_quiet_wait() {
    let mut s = Scheduler::default();
    let mut started = Vec::new();
    // The edit changes twenty times, five milliseconds apart; the generation follows each report.
    for i in 0..20u64 {
        let now = i as f64 * 0.005;
        let v = [view(1, i + 1, &[(7, 0..4096)], &[])];
        let plan = s.step(now, false, 1, &v, &[trigger(1, now)]);
        started.extend(plan.start);
        assert!(plan.cancel.is_empty(), "nothing is running to cancel");
    }
    assert!(started.is_empty(), "nothing starts while the reports go on");
    // Still inside the wait after the last report.
    let v = [view(1, 20, &[(7, 0..4096)], &[])];
    assert!(s.step(0.095 + 0.10, false, 1, &v, &[]).start.is_empty());
    // Quiet long enough: one job for the whole span at the last generation.
    let plan = s.step(0.095 + COALESCE_SECS + 0.001, false, 1, &v, &[]);
    assert_eq!(plan.start.len(), 1);
    assert_eq!(plan.start[0].generation, 20);
    assert_eq!(plan.start[0].range, 0..4096);
    assert_eq!(plan.start[0].clip, ClipId(7));
    // And no second one while it runs.
    assert!(s.step(1.0, false, 1, &v, &[]).start.is_empty());
}

#[test]
fn a_report_over_a_running_job_cancels_it_and_the_next_job_renders_the_whole_edit_again() {
    let mut s = Scheduler::default();
    let v1 = [view(1, 1, &[(7, 0..4096)], &[])];
    s.step(0.0, false, 1, &v1, &[trigger(1, 0.0)]);
    let first = s.step(0.2, false, 1, &v1, &[]);
    assert_eq!(first.start.len(), 1);
    let running = first.start[0].id;

    // The plug-in reports again, over the running job's range, and the generation rises.
    let v2 = [view(1, 2, &[(7, 0..4096)], &[])];
    let plan = s.step(0.3, false, 1, &v2, &[trigger(1, 0.3)]);
    assert_eq!(plan.cancel, vec![running]);
    assert!(plan.start.is_empty(), "the quiet wait starts again");
    assert!(s.running().is_empty());
    // The wait is over: the new job is for the new generation.
    let plan = s.step(0.3 + COALESCE_SECS + 0.001, false, 1, &v2, &[]);
    assert_eq!(plan.start.len(), 1);
    assert_eq!(plan.start[0].generation, 2);
    assert_eq!(plan.start[0].range, 0..4096);
}

#[test]
fn a_report_far_from_a_running_job_leaves_it_running() {
    let mut s = Scheduler::default();
    let v = [view(1, 1, &[(7, 0..4096)], &[4096..8192])];
    s.step(0.0, false, 1, &v, &[trigger(1, 0.0)]);
    let plan = s.step(0.2, false, 1, &v, &[]);
    assert_eq!(plan.start.len(), 1);
    let far = Trigger {
        edit: edit(1),
        range: Some(5000..6000),
        at: 0.3,
    };
    let plan = s.step(0.3, false, 1, &v, &[far]);
    assert!(plan.cancel.is_empty());
    assert_eq!(s.running().len(), 1);
}

#[test]
fn only_what_is_read_and_not_valid_is_rendered() {
    let mut s = Scheduler::default();
    // The buffer is valid for the first 1 024 frames; the clip read them and now reads more.
    let v = [view(1, 1, &[(7, 0..1536)], &[0..1024])];
    s.step(0.0, false, 1, &v, &[]);
    let plan = s.step(0.2, false, 1, &v, &[]);
    assert_eq!(ranges(&plan), vec![(1, 7, 1024..1536)]);
    s.finished(plan.start[0].id);
    // Trimmed back inside: nothing to do.
    let v = [view(1, 1, &[(7, 0..512)], &[0..1536])];
    assert!(s.step(1.0, false, 1, &v, &[]).start.is_empty());
}

#[test]
fn a_clip_that_moves_loops_or_warps_reads_the_same_source_and_renders_nothing() {
    let mut s = Scheduler::default();
    let v = [view(1, 3, &[(7, 100..4000)], &[100..4000])];
    for i in 0..10 {
        let plan = s.step(f64::from(i), false, 1, &v, &[]);
        assert!(plan.start.is_empty());
        assert!(plan.busy.is_empty(), "no CALC for a clip that is current");
    }
    // A second clip of the same edit that reads a part of the same source: nothing either.
    let v = [view(1, 3, &[(7, 100..4000), (8, 200..900)], &[100..4000])];
    assert!(s.step(20.0, false, 1, &v, &[]).start.is_empty());
}

#[test]
fn an_edit_that_never_changed_the_sound_is_not_rendered() {
    let mut s = Scheduler::default();
    let v = [view(1, 0, &[(7, 0..4096)], &[])];
    for i in 0..5 {
        let plan = s.step(f64::from(i), true, 1, &v, &[]);
        assert!(plan.start.is_empty());
        assert!(plan.busy.is_empty());
    }
}

#[test]
fn the_stretch_under_the_playhead_goes_first_and_slots_limit_the_jobs() {
    let mut s = Scheduler::default();
    let mut v = view(1, 1, &[(7, 0..1024), (8, 4096..8192)], &[]);
    v.focus = Some(5000);
    s.step(0.0, false, 2, std::slice::from_ref(&v), &[]);
    let plan = s.step(0.2, false, 1, std::slice::from_ref(&v), &[]);
    assert_eq!(ranges(&plan), vec![(1, 8, 4096..8192)]);
    // Another slot lets the other clip's stretch start.
    let plan = s.step(0.3, false, 2, std::slice::from_ref(&v), &[]);
    assert_eq!(ranges(&plan), vec![(1, 7, 0..1024)]);
    assert!(plan.busy.contains(&edit(1)));
}

#[test]
fn two_clips_that_read_the_same_frames_render_them_once() {
    let mut s = Scheduler::default();
    let v = [view(1, 1, &[(7, 0..2048), (8, 1024..3072)], &[])];
    s.step(0.0, false, 4, &v, &[]);
    let plan = s.step(0.2, false, 4, &v, &[]);
    assert_eq!(ranges(&plan), vec![(1, 7, 0..2048), (1, 8, 2048..3072)]);
}

#[test]
fn a_range_is_widened_to_whole_blocks_inside_the_clip() {
    let mut s = Scheduler::default();
    // The clip's span starts and ends inside a block: the job keeps to it.
    let v = [view(1, 1, &[(7, 100..1000)], &[])];
    s.step(0.0, false, 1, &v, &[]);
    let plan = s.step(0.2, false, 1, &v, &[]);
    assert_eq!(ranges(&plan), vec![(1, 7, 100..1000)]);
    s.finished(plan.start[0].id);
    // A gap in the middle of the span is widened to the blocks around it.
    let v = [view(1, 1, &[(7, 0..2048)], &[0..100, 300..2048])];
    s.step(1.0, false, 1, &v, &[]);
    let plan = s.step(1.2, false, 1, &v, &[]);
    assert_eq!(ranges(&plan), vec![(1, 7, 64..320)]);
}

#[test]
fn a_failed_job_is_not_tried_again_until_the_edit_changes_or_reports() {
    let mut s = Scheduler::default();
    let v = [view(1, 1, &[(7, 0..2048)], &[])];
    s.step(0.0, false, 1, &v, &[]);
    let plan = s.step(0.2, false, 1, &v, &[]);
    s.failed(plan.start[0].id);
    for i in 0..5 {
        let plan = s.step(1.0 + f64::from(i), false, 1, &v, &[]);
        assert!(plan.start.is_empty());
        assert!(plan.busy.is_empty(), "a failed edit is not calculating");
    }
    // The plug-in reports again: it is tried again after the wait.
    s.step(10.0, false, 1, &v, &[trigger(1, 10.0)]);
    assert_eq!(s.step(10.2, false, 1, &v, &[]).start.len(), 1);
    // A new generation also tries again.
    let mut s = Scheduler::default();
    s.step(0.0, true, 1, &v, &[]);
    let id = s.running()[0].id;
    s.failed(id);
    let v2 = [view(1, 2, &[(7, 0..2048)], &[])];
    assert_eq!(s.step(5.0, true, 1, &v2, &[]).start.len(), 1);
}

#[test]
fn a_save_does_not_wait_for_the_quiet_time() {
    let mut s = Scheduler::default();
    let v = [view(1, 1, &[(7, 0..2048)], &[])];
    assert_eq!(s.step(0.0, true, 1, &v, &[trigger(1, 0.0)]).start.len(), 1);
}

#[test]
fn a_job_whose_edit_is_gone_is_cancelled() {
    let mut s = Scheduler::default();
    let v = [view(1, 1, &[(7, 0..2048)], &[])];
    s.step(0.0, true, 1, &v, &[]);
    let id = s.running()[0].id;
    let plan = s.step(1.0, false, 1, &[], &[]);
    assert_eq!(plan.cancel, vec![id]);
    assert!(s.running().is_empty());
}

#[test]
fn subtracting_ranges_splits_and_trims() {
    assert_eq!(subtract(&[0..100], &[20..30, 90..120]), vec![0..20, 30..90]);
    assert_eq!(subtract(&[0..100], &[0..100]), Vec::<Range<u64>>::new());
    assert_eq!(subtract(&[0..10, 20..30], &[5..25]), vec![0..5, 25..30]);
    let mut set = vec![0..10];
    add(&mut set, 10..20);
    add(&mut set, 40..50);
    assert_eq!(set, vec![0..20, 40..50]);
}
