//! The background jobs list and its lamp on the transport bar.

use super::*;
use crate::offline_sink::OfflineSink;
use atomik_model::empty_doc;

fn core() -> AppCore<OfflineSink> {
    AppCore::with_doc(OfflineSink::new(), empty_doc(), None)
}

#[test]
fn a_quiet_core_has_no_background_job_and_the_lamp_is_dark() {
    let mut core = core();
    assert!(core.background_jobs().is_empty());
    core.frame();
    assert!(core.transport_bar().jobs().is_empty());
}

#[test]
fn a_running_job_is_named_and_lights_the_lamp_until_it_ends() {
    let mut core = core();
    // An import or an asset load in flight.
    core.audio.pending = 2;
    assert_eq!(core.background_jobs(), ["Loading audio files"]);
    core.frame();
    assert_eq!(core.transport_bar().jobs(), ["Loading audio files"]);
    let p = core.transport_bar().jobs_center();
    let help = core.transport_bar().help_at(p).unwrap();
    assert_eq!(help.text, "Running in the background: Loading audio files");
    core.audio.pending = 0;
    core.frame();
    assert!(core.transport_bar().jobs().is_empty());
}

#[test]
fn several_jobs_are_listed_in_a_stable_order() {
    let mut core = core();
    core.audio.pending = 1;
    core.set_cpu_meters(true);
    let jobs = core.background_jobs();
    assert_eq!(jobs, ["Loading audio files"], "a display switch is no job");
    core.audio.pending = 0;
    assert!(core.background_jobs().is_empty());
}
