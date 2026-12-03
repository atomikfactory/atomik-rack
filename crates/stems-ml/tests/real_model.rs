//! Checks against the real Spleeter file, only when it is on this computer.
//!
//! Set `ATOMIK_SPLEETER_ARCHIVE` to the path of Deezer's `4stems.tar.gz` and run
//! `cargo test -p atomik-stems-ml --release --test real_model -- --ignored --nocapture`.
//! The tests are `#[ignore]` otherwise (and skip when the variable is not set). The file is never
//! in the repository and never copied: it is only read.
//!
//! The model is not bit-exact across computers, so the checks are about shape and sanity, with
//! margins: the layout of the checkpoint, the pinned hash, each stem of a synthetic mix
//! correlating best with its own source, and the stems adding up to the mix.

use atomik_download::sha256_hex;
use atomik_stems::{Stem, StemError, StemSink};
use atomik_stems_ml::model::ARCHIVE;
use atomik_stems_ml::{Checkpoint, Spleeter};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn archive() -> Option<PathBuf> {
    let path = std::env::var_os("ATOMIK_SPLEETER_ARCHIVE").map(PathBuf::from)?;
    if path.is_file() {
        Some(path)
    } else {
        eprintln!("ATOMIK_SPLEETER_ARCHIVE is not a file: skipped");
        None
    }
}

struct Collect(Vec<(Stem, [Vec<f32>; 2])>);

impl StemSink for Collect {
    fn write(&mut self, stem: Stem, l: &[f32], r: &[f32]) -> Result<(), StemError> {
        let (_, [pl, pr]) = self.0.iter_mut().find(|(s, _)| *s == stem).unwrap();
        pl.extend_from_slice(l);
        pr.extend_from_slice(r);
        Ok(())
    }
}

/// A small deterministic noise source.
struct Noise(u64);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

const RATE: f64 = 44_100.0;

/// The three sources of the test mix, mono, `seconds` long: drum hits, a plucked bass line and
/// a voiced tone (a harmonic series with formant bumps, vibrato and syllables).
fn sources(seconds: usize) -> [Vec<f32>; 3] {
    let n = seconds * 44_100;
    let mut noise = Noise(0x9e37_79b9_7f4a_7c15);
    let beat = 0.5; // 120 bpm
    let mut drums = vec![0f32; n];
    let mut bass = vec![0f32; n];
    let mut voice = vec![0f32; n];
    let beats = (seconds as f64 / beat) as usize;
    let notes = [55.0, 65.41, 49.0, 73.42];
    for b in 0..beats {
        let at = (b as f64 * beat * RATE) as usize;
        // Kick on every beat: a sine that falls from 120 to 45 Hz.
        for i in 0..(0.25 * RATE) as usize {
            let t = i as f64 / RATE;
            let f = 45.0 + 75.0 * (-t * 30.0).exp();
            let phase =
                2.0 * std::f64::consts::PI * (45.0 * t + 75.0 * (1.0 - (-t * 30.0).exp()) / 30.0);
            let _ = f;
            if at + i < n {
                drums[at + i] += (0.9 * (-t * 14.0).exp() * phase.sin()) as f32;
            }
        }
        // Snare on 2 and 4: noise with a short tone.
        if b % 2 == 1 {
            for i in 0..(0.2 * RATE) as usize {
                let t = i as f64 / RATE;
                if at + i < n {
                    let tone = (2.0 * std::f64::consts::PI * 190.0 * t).sin() as f32;
                    drums[at + i] += (0.5 * noise.next() + 0.3 * tone) * (-t * 22.0).exp() as f32;
                }
            }
        }
        // Hats on the eighths: very short, bright noise (a difference of two samples).
        for half in 0..2 {
            let h = at + half * (0.5 * beat * RATE) as usize;
            let mut last = 0.0;
            for i in 0..(0.05 * RATE) as usize {
                let t = i as f64 / RATE;
                let x = noise.next();
                if h + i < n {
                    drums[h + i] += 0.25 * (x - last) * (-t * 70.0).exp() as f32;
                }
                last = x;
            }
        }
        // Bass: a plucked low note on every beat.
        let f0 = notes[(b / 4) % 4];
        for i in 0..(0.45 * RATE) as usize {
            let t = i as f64 / RATE;
            if at + i < n {
                let p = 2.0 * std::f64::consts::PI * f0 * t;
                let v = p.sin() + 0.4 * (2.0 * p).sin() + 0.15 * (3.0 * p).sin();
                bass[at + i] += (0.5 * v * (-t * 4.0).exp() * (1.0 - (-t * 200.0).exp())) as f32;
            }
        }
    }
    // The voice: syllables of 0.4 s every 0.6 s, a melody between 190 and 260 Hz, vibrato.
    let mut phase = 0.0f64;
    let melody = [200.0, 225.0, 250.0, 225.0, 190.0, 215.0, 240.0, 260.0];
    for (i, v) in voice.iter_mut().enumerate() {
        let t = i as f64 / RATE;
        let syllable = (t / 0.6) as usize;
        let into = t - syllable as f64 * 0.6;
        if into > 0.4 {
            continue;
        }
        let env = (into * 40.0).min(1.0) * ((0.4 - into) * 40.0).min(1.0);
        let f0 = melody[syllable % melody.len()]
            * (1.0 + 0.012 * (2.0 * std::f64::consts::PI * 5.5 * t).sin());
        phase += 2.0 * std::f64::consts::PI * f0 / RATE;
        let mut s = 0.0;
        for h in 1..=24 {
            let f = f0 * f64::from(h);
            if f > 5_000.0 {
                break;
            }
            let formant = (-((f - 700.0) / 350.0).powi(2)).exp()
                + 0.6 * (-((f - 1_250.0) / 450.0).powi(2)).exp()
                + 0.15;
            s += formant / f64::from(h).sqrt() * (phase * f64::from(h)).sin();
        }
        *v = (0.22 * env * s) as f32 + 0.004 * noise.next();
    }
    [voice, drums, bass]
}

fn mono(l: &[f32], r: &[f32]) -> Vec<f32> {
    l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect()
}

fn correlation(a: &[f32], b: &[f32]) -> f64 {
    let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        ab += f64::from(*x) * f64::from(*y);
        aa += f64::from(*x) * f64::from(*x);
        bb += f64::from(*y) * f64::from(*y);
    }
    ab / (aa.sqrt() * bb.sqrt() + 1e-20)
}

#[test]
#[ignore = "needs ATOMIK_SPLEETER_ARCHIVE (the real model file)"]
fn the_real_file_matches_the_pinned_size_and_hash_and_has_the_layout_the_networks_need() {
    let Some(path) = archive() else { return };
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len() as u64, ARCHIVE.size);
    assert_eq!(sha256_hex(&bytes), ARCHIVE.sha256);
    let ck = Checkpoint::open(&path).unwrap();
    // 4 networks x (7 convolutions, 6 transposed convolutions, 12 batch norms of 4 variables).
    let count = ck.names().count();
    assert_eq!(count, 4 * (7 * 2 + 6 * 2 + 12 * 4) + 1, "{count} variables");
    assert_eq!(ck.shape("conv2d/kernel"), Some(&[5, 5, 2, 16][..]));
    assert_eq!(ck.shape("conv2d_5/kernel"), Some(&[5, 5, 256, 512][..]));
    assert_eq!(ck.shape("conv2d_6/kernel"), Some(&[4, 4, 1, 2][..]));
    assert_eq!(
        ck.shape("conv2d_transpose/kernel"),
        Some(&[5, 5, 256, 512][..])
    );
    assert_eq!(
        ck.shape("conv2d_transpose_5/kernel"),
        Some(&[5, 5, 1, 32][..])
    );
    assert_eq!(ck.shape("conv2d_27/kernel"), Some(&[4, 4, 1, 2][..]));
    assert_eq!(
        ck.shape("batch_normalization_47/moving_variance"),
        Some(&[1][..])
    );
    // Every network builds from it.
    Spleeter::load(&path).unwrap();
}

#[test]
#[ignore = "needs ATOMIK_SPLEETER_ARCHIVE (the real model file)"]
#[allow(clippy::disallowed_methods)]
// Justification: the test reports how long the load and the separation take on this computer.
fn each_stem_of_a_synthetic_mix_correlates_best_with_its_own_source() {
    let Some(path) = archive() else { return };
    let seconds: usize = std::env::var("ATOMIK_SPLEETER_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(24);
    let [voice, drums, bass] = sources(seconds);
    let mix: Vec<f32> = (0..voice.len())
        .map(|i| 0.8 * (voice[i] + drums[i] + bass[i]))
        .collect();
    let started = std::time::Instant::now();
    let mut model = Spleeter::load(&path).unwrap();
    if std::env::var("ATOMIK_SPLEETER_SERIAL").is_ok() {
        model.set_parallel(false);
    }
    eprintln!("load: {:.2} s", started.elapsed().as_secs_f64());
    let started = std::time::Instant::now();
    let mut sink = Collect(
        Stem::ALL
            .iter()
            .map(|&s| (s, [Vec::new(), Vec::new()]))
            .collect(),
    );
    model
        .separate(
            &mix,
            &mix,
            &Stem::ALL,
            &mut sink,
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
    let took = started.elapsed().as_secs_f64();
    eprintln!(
        "separate: {took:.2} s for {seconds} s of audio ({:.2}x real time)",
        seconds as f64 / took
    );
    let stems: Vec<Vec<f32>> = Stem::ALL
        .iter()
        .map(|s| {
            let (_, [l, r]) = sink.0.iter().find(|(x, _)| x == s).unwrap();
            mono(l, r)
        })
        .collect();
    // The four add up to the mix.
    let worst = (0..mix.len())
        .map(|i| {
            (stems.iter().map(|s| s[i]).sum::<f32>() - 0.8 * (voice[i] + drums[i] + bass[i])).abs()
        })
        .fold(0.0, f32::max);
    assert!(worst < 1e-3, "the stems add up to the mix: {worst}");
    // Correlation of each of the first three stems with each source.
    let sources = [&voice, &drums, &bass];
    let names = ["vocals", "drums", "bass"];
    for (s, stem) in stems.iter().take(3).enumerate() {
        let row: Vec<f64> = sources.iter().map(|src| correlation(stem, src)).collect();
        eprintln!("{} stem vs voice/drums/bass: {row:.3?}", names[s]);
        let best = row
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i);
        assert_eq!(
            best,
            Some(s),
            "the {} stem should match the {} source",
            names[s],
            names[s]
        );
    }
}
