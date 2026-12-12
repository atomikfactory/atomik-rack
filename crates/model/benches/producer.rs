//! Opening and saving a big producer project (`producer_song_doc`: 64 tracks in 4 folders, about
//! 1,500 clips holding 40,000 notes, two inserts on every channel, 8 FX returns). Run:
//! `cargo bench -p atomik-model --bench producer`; a filter argument selects a case
//! (`-- producer/load`). Each case prints criterion's report and a line `median .. p99 ..`.
#![allow(
    clippy::disallowed_methods,
    reason = "wall-clock timing is the point of a benchmark"
)]

use atomik_model::stress::producer_song_doc;
use atomik_model::{load_project, save_project};
use atomik_testkit::bench::{Recorder, SAMPLES, once_mode, time_once};
use criterion::Criterion;
use std::time::Duration;

type Case = (String, Box<dyn FnMut() -> usize>);

fn main() {
    let mut reg = atomik_device_sdk::Registry::new();
    atomik_devices::register_all(&mut reg).expect("built-in devices register");
    let doc = producer_song_doc(&reg, 1);
    let text = save_project(&doc);
    let mut all: Vec<Case> = Vec::new();
    all.push((
        "producer/save".into(),
        Box::new(move || save_project(&doc).len()),
    ));
    all.push((
        "producer/load".into(),
        Box::new(move || {
            load_project(&text, &reg)
                .expect("generated project loads")
                .devices
                .len()
        }),
    ));
    if once_mode() {
        for (name, f) in &mut all {
            println!("{name}: once {:.6} s", time_once(f));
        }
        return;
    }
    let mut c = Criterion::default()
        .sample_size(SAMPLES)
        .warm_up_time(Duration::from_millis(100))
        .measurement_time(Duration::from_millis(500))
        .configure_from_args();
    for (name, f) in &mut all {
        let id = format!("document/{name}");
        let rec = Recorder::new();
        c.bench_function(&id, |b| b.iter_custom(rec.runner(&mut *f)));
        rec.report(&id);
    }
    c.final_summary();
}
