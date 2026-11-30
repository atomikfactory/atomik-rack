//! The musical context reaches the strict ARA test plugin as the song's tempo and meter: tempo
//! entries and bar signatures read through the host's content access table, for a song with
//! tempo steps and a steep ramp. The plug-in derives every bar line from what it read exactly as
//! a plug-in does (linear between entries), and each lands within one frame of the song's own
//! frame for that position. The song's tempo map is the one the engine uses.

mod support;

use atomik_core::PPQ;
use atomik_plugin_ara::*;
use atomik_test_ara_core::{Flavor, factory, snapshot, take_violations};
use std::sync::Arc;
use support::{RATE, Song, bar};

/// The time the plug-in puts at a quarter position: linear between the entries it read, the
/// first and the last stretch carried on past the ends (as the interface says).
fn plugin_seconds(entries: &[(f64, f64)], quarter: f64) -> f64 {
    let last = entries.len() - 2;
    let i = entries
        .windows(2)
        .position(|w| quarter < w[1].1)
        .unwrap_or(last);
    let ((t0, q0), (t1, q1)) = (entries[i], entries[i + 1]);
    t0 + (t1 - t0) * (quarter - q0) / (q1 - q0)
}

/// The quarter positions of every bar line the signatures give, up to `end` quarters.
fn bar_lines(bars: &[(i32, i32, f64)], end: f64) -> Vec<f64> {
    let mut lines = Vec::new();
    for (i, &(num, den, from)) in bars.iter().enumerate() {
        let to = bars.get(i + 1).map_or(end, |b| b.2);
        let length = f64::from(num) * 4.0 / f64::from(den);
        let mut at = from;
        while at < to - 1e-9 {
            lines.push(at);
            at += length;
        }
    }
    lines
}

fn make_document() -> (std::rc::Rc<AraHost>, DocumentController) {
    // SAFETY: the factory is the test plug-in's static data, valid for the process.
    let host = unsafe { AraHost::open(factory(Flavor::Normal)) }.expect("the host opens");
    let doc = host
        .create_document(DocumentConfig {
            name: "Song".into(),
            rate: RATE,
            opener: Arc::new(MemoryOpener::new()),
        })
        .expect("a document");
    (host, doc)
}

fn graph_with(context: ContextSpec) -> GraphSpec {
    GraphSpec {
        name: "Song".into(),
        context: Some(context),
        ..GraphSpec::default()
    }
}

/// The tempo entries `(time, quarter)` and bar signatures `(numerator, denominator, quarter)` the
/// plug-in read.
type Read = (Vec<(f64, f64)>, Vec<(i32, i32, f64)>);

/// What the plug-in read: its entries and signatures.
fn read(doc: &DocumentController) -> Read {
    let seen = snapshot(doc.controller_ref()).expect("the plug-in's document");
    let c = seen.contexts.into_iter().next().expect("a musical context");
    (c.tempo, c.bars)
}

/// Checks every bar line of `song` the plug-in can derive against the song's own frame.
fn assert_bar_lines_within_a_frame(song: &Song, tempo: &[(f64, f64)], bars: &[(i32, i32, f64)]) {
    let lines = bar_lines(bars, 64.0);
    assert!(lines.len() > 10, "{} bar lines", lines.len());
    let mut worst = 0.0f64;
    for q in lines {
        let plugin = plugin_seconds(tempo, q) * Song::rate();
        let song_frame = song
            .table
            .map()
            .song_frame((q * PPQ as f64).round() as i64, Song::rate());
        let off = (plugin - song_frame as f64).abs();
        worst = worst.max(off);
        assert!(
            off <= 1.0,
            "the bar line at quarter {q}: the plug-in puts it at frame {plugin}, the song at {song_frame}"
        );
    }
    eprintln!(
        "worst bar line off by {worst:.4} frames, {} entries",
        tempo.len()
    );
}

#[test]
fn bar_lines_land_within_one_frame_of_the_songs_for_steps_and_a_ramp() {
    let song = Song::stepped_and_ramped();
    let end = song.table.map().song_frame(64 * PPQ, Song::rate());
    let context = musical_context("Song", &song, end);
    let (_host, mut doc) = make_document();
    doc.apply(&plan(doc.graph(), &graph_with(context.clone())))
        .expect("the context is made");

    let (tempo, bars) = read(&doc);
    assert_eq!(tempo.len(), context.tempo.len());
    assert!(
        tempo[0].0.abs() < 1e-12 && tempo[0].1.abs() < 1e-9,
        "quarter 0 at time 0"
    );
    assert!(
        tempo.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1),
        "entries in time order, quarters rising"
    );
    assert_eq!(
        bars,
        vec![(4, 4, 0.0), (3, 4, 32.0), (7, 8, 44.0)],
        "the signatures as the song has them"
    );
    assert_bar_lines_within_a_frame(&song, &tempo, &bars);
    assert!(
        tempo.len() < 2_000,
        "a ramp needs a bounded number of entries, got {}",
        tempo.len()
    );

    // A plain 16-quarter step map needs far fewer entries than the ramp one: the ramp is what
    // costs entries.
    let flat = Song::new(
        &[(0, 120.0, false), (16, 90.0, false)],
        vec![bar(0.0, 4, 4)],
    );
    let flat_context = musical_context("Song", &flat, end);
    assert!(
        flat_context.tempo.len() <= 4,
        "{} entries",
        flat_context.tempo.len()
    );

    drop(doc);
    assert_eq!(take_violations(), vec![]);
    assert_eq!(take_asserts(), vec![]);
}

#[test]
fn a_changed_tempo_map_is_read_again_by_the_plugin_inside_the_edit_cycle() {
    let first = Song::stepped_and_ramped();
    let end = first.table.map().song_frame(64 * PPQ, Song::rate());
    let (_host, mut doc) = make_document();
    doc.apply(&plan(
        doc.graph(),
        &graph_with(musical_context("Song", &first, end)),
    ))
    .expect("the context is made");
    let (before, _) = read(&doc);

    // The ramp's target and a new meter change: the plug-in reads both again.
    let second = Song::new(
        &[
            (0, 120.0, false),
            (16, 90.0, false),
            (32, 100.0, true),
            (48, 150.0, false),
        ],
        vec![bar(0.0, 4, 4), bar(32.0, 5, 4)],
    );
    let next = graph_with(musical_context("Song", &second, end));
    let ops = plan(doc.graph(), &next);
    assert!(
        ops.iter()
            .any(|op| matches!(op, GraphOp::PutContext { .. })),
        "the change is a context edit"
    );
    doc.apply(&ops).expect("the context is updated");
    let (after, bars) = read(&doc);
    assert_ne!(before, after, "the plug-in has the new tempo entries");
    assert_eq!(bars, vec![(4, 4, 0.0), (5, 4, 32.0)]);
    assert_bar_lines_within_a_frame(&second, &after, &bars);
    drop(doc);
    assert_eq!(take_violations(), vec![]);
    assert_eq!(take_asserts(), vec![]);
}
