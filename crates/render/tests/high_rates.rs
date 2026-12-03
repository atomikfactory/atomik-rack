//! A project at 88.2 and 192 kHz bounces deterministically: the demo project of the format corpus,
//! moved to each rate the way File > Convert Sample Rate moves it (its ticks do not change), gives
//! the same bytes at every host block size and worker count (with the render path under the
//! allocation guard), plays as long and about as loud as at 48 kHz, and its exact bytes are pinned
//! on Windows x86-64 only (the other platforms' math libraries differ in the last bits; see
//! `docs/TESTING.md`, "Golden files"). After an intentional change to the sound, regenerate the
//! pins on Windows x86-64 with
//!
//! ```text
//! ATOMIK_UPDATE_GOLDEN=1 cargo test -p atomik-render --test high_rates
//! ```

atomik_testkit::install_alloc_guard!();

mod common;

use atomik_model::{Command, Document, load_project, save_project};
use atomik_render::default_registry;
use atomik_render::project::ProjectOptions;
use common::render_guarded;
use std::num::NonZeroUsize;

const RATES: [u32; 2] = [88_200, 192_000];

fn demo() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../model/tests/fixtures/corpus/atomik-v50.atomik");
    std::fs::read_to_string(path).expect("the corpus file of format 50")
}

/// The demo project at `rate`.
fn at_rate(rate: u32) -> String {
    let reg = default_registry();
    let doc = load_project(&demo(), &reg).expect("the demo loads");
    if rate == doc.sample_rate {
        return save_project(&doc);
    }
    let mut d = Document::new(doc);
    d.apply(
        Command::ConvertSampleRate {
            rate,
            assets: Vec::new(),
        },
        &reg,
    )
    .expect("a project with no audio converts without copies");
    assert_eq!(d.doc().sample_rate, rate);
    save_project(d.doc())
}

fn bounce(text: &str, block: usize, workers: u16) -> Vec<Vec<f32>> {
    let options = ProjectOptions {
        host_block: NonZeroUsize::new(block).unwrap(),
        workers,
        loop_count: None,
    };
    // Every batch of the render runs under the allocation guard: the bounce also shows that the
    // render path allocates nothing at these rates.
    let registry = default_registry();
    let doc = load_project(text, &registry).expect("the project loads");
    render_guarded(&doc, &registry, &options)
        .expect("the project bounces")
        .channels
}

fn rms_db(channels: &[Vec<f32>]) -> f64 {
    let (sum, n) = channels
        .iter()
        .flatten()
        .fold((0.0f64, 0usize), |(s, n), x| {
            (s + f64::from(*x).powi(2), n + 1)
        });
    10.0 * (sum / n as f64).log10()
}

#[test]
fn a_bounce_does_not_depend_on_the_block_size_or_the_workers_at_the_new_rates() {
    for rate in RATES {
        let text = at_rate(rate);
        let reference = bounce(&text, 512, 0);
        assert!(
            reference.iter().flatten().any(|s| s.abs() > 1.0e-3),
            "{rate}: not silent"
        );
        assert!(reference.iter().flatten().all(|s| s.is_finite()), "{rate}");
        for (block, workers) in [(64, 0), (333, 0), (1024, 0), (64, 2), (1000, 3)] {
            assert!(
                bounce(&text, block, workers) == reference,
                "{rate} Hz differs at block {block} with {workers} workers"
            );
        }
    }
}

#[test]
fn a_project_at_a_new_rate_plays_as_long_and_about_as_loud_as_at_48_khz() {
    let base = bounce(&at_rate(48_000), 512, 0);
    let base_db = rms_db(&base);
    for rate in RATES {
        let out = bounce(&at_rate(rate), 512, 0);
        assert_eq!(out.len(), base.len(), "{rate}: channels");
        let want = base[0].len() as f64 * f64::from(rate) / 48_000.0;
        let got = out[0].len() as f64;
        assert!(
            (got - want).abs() <= want * 0.01 + 64.0,
            "{rate}: {got} frames, wanted about {want}"
        );
        let db = rms_db(&out);
        assert!(
            (db - base_db).abs() < 1.5,
            "{rate}: {db} dB against {base_db} dB at 48 kHz"
        );
    }
}

/// Exact bytes of each bounce (Windows x86-64 only).
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
#[test]
fn the_new_rates_hash_as_pinned_on_windows() {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    let got: serde_json::Map<String, Value> = RATES
        .iter()
        .map(|rate| {
            let mut hasher = Sha256::new();
            for channel in bounce(&at_rate(*rate), 512, 0) {
                for sample in channel {
                    hasher.update(sample.to_le_bytes());
                }
            }
            let hex: String = hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            (format!("{rate}"), json!(hex))
        })
        .collect();
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/high_rates.f32.sha256.json");
    if std::env::var_os("ATOMIK_UPDATE_GOLDEN").is_some_and(|v| v == "1") {
        std::fs::write(&path, serde_json::to_string_pretty(&got).unwrap() + "\n").unwrap();
    }
    let want: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(
        Value::Object(got),
        want,
        "a bounce changed (see the module docs)"
    );
}
