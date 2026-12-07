//! The per-strip report and the masking matrix on synthetic signals: levels, crest factor, width,
//! low end lost in mono, bands against the master, the pairs that cover each other, and the same
//! numbers on every run.

use atomik_dsp::masking::{BANDS, SILENT_DB, analyse, band_of};
use atomik_dsp::mixcheck::measure;
use atomik_model::{DeviceKey, SocketRef, StemKind, StemSource};
use atomik_render::mixcheck::{Measured, Rendered};
use atomik_render::strip_stats::{StripReport, strip_report};

const RATE: u32 = 48_000;

fn source(kind: StemKind, name: &str) -> StemSource {
    let key = DeviceKey(name.to_owned());
    let tap = |s: &str| SocketRef {
        device: key.clone(),
        socket: s.to_owned(),
    };
    StemSource {
        kind,
        key: key.clone(),
        name: name.to_owned(),
        tap: [tap("out_l"), tap("out_r")],
        dry: None,
        pre_fader: None,
    }
}

fn measured(kind: StemKind, name: &str, left: &[f32], right: &[f32]) -> Measured {
    Measured {
        source: source(kind, name),
        stats: measure(left, right, RATE),
        map: analyse(left, right, RATE),
    }
}

/// Four seconds of the sum of sines `(hz, amplitude)`.
fn mix(parts: &[(f32, f32)]) -> Vec<f32> {
    let n = 4 * RATE as usize;
    let mut out = vec![0.0; n];
    for &(hz, amp) in parts {
        for (i, o) in out.iter_mut().enumerate() {
            *o += amp * (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin();
        }
    }
    out
}

fn rendered(signals: Vec<Measured>) -> Rendered {
    Rendered {
        rate: RATE,
        signals,
        feeds: Vec::new(),
    }
}

fn report() -> StripReport {
    let kick = mix(&[(63.0, 0.5)]);
    let bass = mix(&[(63.0, 0.25)]);
    let lead = mix(&[(2000.0, 0.2)]);
    let master: Vec<f32> = (0..kick.len())
        .map(|i| kick[i] + bass[i] + lead[i])
        .collect();
    let signals = vec![
        measured(StemKind::Channel, "kick", &kick, &kick),
        measured(StemKind::Channel, "bass", &bass, &bass),
        measured(StemKind::Channel, "lead", &lead, &lead),
        measured(StemKind::Master, "master", &master, &master),
    ];
    strip_report(&rendered(signals), None)
}

#[test]
fn each_strip_reads_its_level_crest_width_and_low_end_in_mono() {
    let r = report();
    assert_eq!(r.strips.len(), 3, "channels, not the master");
    let (kick, lead) = (&r.strips[0], &r.strips[2]);
    // A sine of amplitude 0.5: -9.03 dBFS RMS, 3.01 dB of crest.
    assert!((kick.rms_db + 9.03).abs() < 0.2, "{}", kick.rms_db);
    assert!((kick.crest_db - 3.01).abs() < 0.2, "{}", kick.crest_db);
    assert!(kick.width < 0.01 && kick.correlation > 0.99);
    assert!(kick.low_lost_db < 0.1, "{}", kick.low_lost_db);
    // A sine of amplitude 0.2: -17.0 dBFS, with no low end to lose.
    assert!((lead.rms_db + 17.0).abs() < 0.3, "{}", lead.rms_db);
    assert!(lead.low_lost_db < 0.1);
    let master = r.master.as_ref().expect("master");
    assert_eq!(master.kind, StemKind::Master);
}

#[test]
fn a_strip_out_of_phase_in_the_low_end_loses_it_in_mono() {
    let low = mix(&[(60.0, 0.5)]);
    let inv: Vec<f32> = low.iter().map(|x| -x).collect();
    let signals = vec![
        measured(StemKind::Channel, "sub", &low, &inv),
        measured(StemKind::Master, "master", &low, &low),
    ];
    let r = strip_report(&rendered(signals), None);
    assert!(
        r.strips[0].low_lost_db > 30.0,
        "{}",
        r.strips[0].low_lost_db
    );
    assert!(r.strips[0].correlation < -0.99 && r.strips[0].width > 0.99);
}

#[test]
fn bands_are_against_the_master_and_silent_where_the_strip_has_nothing() {
    let r = report();
    let kick = &r.strips[0];
    let low = band_of(63.0);
    // The kick is the strongest part of the master at 63 Hz: a few dB under it.
    assert!(
        kick.bands[low] < 0.0 && kick.bands[low] > -6.0,
        "{}",
        kick.bands[low]
    );
    let high = band_of(2000.0);
    assert_eq!(kick.bands[high], SILENT_DB, "no content at 2 kHz");
    assert_eq!(r.strips[2].bands[low], SILENT_DB);
    assert!(
        r.strips[2].bands[high] < 0.1 && r.strips[2].bands[high] > -1.0,
        "the lead is the master at 2 kHz: {}",
        r.strips[2].bands[high]
    );
    assert!(kick.bands.iter().filter(|b| **b > SILENT_DB).count() < BANDS);
}

#[test]
fn the_matrix_names_the_louder_track_as_the_masker_of_the_overlap() {
    let r = report();
    let top = r.pairs.first().expect("kick and bass overlap at 63 Hz");
    assert_eq!((top.masker, top.masked), (0, 1), "the kick covers the bass");
    assert!(
        (top.bands[band_of(63.0)] - 33.4).abs() < 1.0,
        "a 6 dB lead scores a third of the time it lasts, all of the range: {}",
        top.bands[band_of(63.0)]
    );
    assert_eq!(top.worst, band_of(63.0));
    assert!(!top.ranges.is_empty());
    assert!(
        r.pairs
            .iter()
            .all(|p| (p.masker, p.masked) != (2, 0) && (p.masker, p.masked) != (0, 2)),
        "the lead sits in another band"
    );
}

#[test]
fn the_same_signals_give_the_same_report() {
    assert_eq!(report(), report());
}
