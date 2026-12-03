//! Tests of the physical-modelling blocks: the tuning of a bar, a reed tube and a flute against an
//! exact spectral fit at every sample rate, the decay of a bar and of the material, the mallet, the
//! bow, and the numerics (bounded, finite, deterministic).

#![allow(clippy::needless_range_loop, clippy::float_cmp)]

use super::*;
use crate::pluck::{PluckString, StringTone};

fn cents(a: f64, b: f64) -> f64 {
    1200.0 * (a / b).log2()
}

/// The frequency of the strongest component near `guess`: the maximum of the Hann-windowed
/// spectrum, found by golden-section search over plus or minus 1.5 %.
fn fit_hz(x: &[f32], sr: f64, guess: f64) -> f64 {
    let n = x.len();
    let win: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
        .collect();
    let mag = |f: f64| -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, s) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * f * i as f64 / sr;
            let v = f64::from(*s) * win[i];
            re += v * a.cos();
            im += v * a.sin();
        }
        re * re + im * im
    };
    let (mut lo, mut hi) = (guess * 0.985, guess * 1.015);
    let phi = 0.618_033_988_749_895;
    let (mut a, mut b) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
    let (mut fa, mut fb) = (mag(a), mag(b));
    for _ in 0..40 {
        if fa > fb {
            hi = b;
            b = a;
            fb = fa;
            a = hi - phi * (hi - lo);
            fa = mag(a);
        } else {
            lo = a;
            a = b;
            fa = fb;
            b = lo + phi * (hi - lo);
            fb = mag(b);
        }
    }
    0.5 * (lo + hi)
}

fn key_hz(key: i32) -> f64 {
    440.0 * ((f64::from(key) - 69.0) / 12.0).exp2()
}

fn amp_at(x: &[f32], hz: f64, sr: f64) -> f64 {
    let (mut re, mut im) = (0.0f64, 0.0f64);
    for (i, s) in x.iter().enumerate() {
        let a = std::f64::consts::TAU * hz * i as f64 / sr;
        re += f64::from(*s) * a.cos();
        im += f64::from(*s) * a.sin();
    }
    2.0 * (re * re + im * im).sqrt() / x.len() as f64
}

const RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

fn bar_tone(tuning: usize) -> BarTone {
    BarTone {
        decay_s: 4.0,
        material: 1.0,
        brightness: 1.0,
        position: 0.3,
        tuning,
    }
}

fn struck_bar(sr: f32, hz: f32, tone: &BarTone, n: usize) -> Vec<f32> {
    let mut bar = Bar::new(sr);
    bar.set(hz, tone);
    let mut m = Mallet::new(sr);
    m.start(&StrikeParams {
        period: sr / hz,
        contact_s: 0.001,
        impulse: 1.0,
        position: 0.0,
    });
    (0..n).map(|_| bar.tick(m.sample())).collect()
}

#[test]
fn a_bar_rings_at_the_frequencies_of_its_tuning_at_every_sample_rate() {
    for sr in RATES {
        for tuning in 0..BAR_RATIOS.len() {
            for key in [36, 48, 60, 72, 84] {
                // The bell has partials a few hertz apart in the bass: the fit cannot tell them.
                if tuning == 2 && key < 60 {
                    continue;
                }
                let hz = key_hz(key);
                let n = (1.2 * f64::from(sr)) as usize;
                let x = struck_bar(sr, hz as f32, &bar_tone(tuning), n);
                let from = (0.1 * f64::from(sr)) as usize;
                let w = &x[from..from + 16_384];
                for (k, &ratio) in BAR_RATIOS[tuning].iter().take(3).enumerate() {
                    let want = hz * ratio;
                    if want > 0.4 * f64::from(sr) {
                        continue;
                    }
                    let got = fit_hz(w, f64::from(sr), want);
                    let off = cents(got, want).abs();
                    assert!(
                        off < 1.0,
                        "tuning {tuning} key {key} mode {k} at {sr}: {off:.3} cents"
                    );
                }
            }
        }
    }
}

#[test]
fn the_modes_above_the_limit_are_left_out_and_nothing_blows_up() {
    for sr in RATES {
        let x = struck_bar(sr, 9_000.0, &bar_tone(1), 20_000);
        assert!(x.iter().all(|s| s.is_finite() && s.abs() < 50.0));
        assert!(x.iter().any(|s| s.abs() > 1e-4));
    }
}

#[test]
fn the_decay_sets_the_fall_of_the_first_mode_and_wood_dulls_the_rest() {
    let sr = 48_000.0f32;
    let hz = 400.0;
    let tone = BarTone {
        decay_s: 2.0,
        material: 1.0,
        brightness: 0.5,
        position: 0.3,
        tuning: 3,
    };
    let x = struck_bar(sr, hz, &tone, 4 * 48_000);
    let win = |t: f64| {
        let a = (t * 48_000.0) as usize;
        &x[a..a + 9_600]
    };
    let fall =
        20.0 * (amp_at(win(1.0), 400.0, 48_000.0) / amp_at(win(0.2), 400.0, 48_000.0)).log10();
    let want = -60.0 * 0.8 / 2.0;
    assert!(
        (fall - want).abs() < 4.0,
        "fell {fall:.1} dB, wanted {want:.1}"
    );

    // Wood: the fifth partial is far lower against the first than for metal.
    let ratio = |material: f32| -> f64 {
        let t = BarTone { material, ..tone };
        let x = struck_bar(sr, hz, &t, 24_000);
        amp_at(&x[2_000..12_000], 400.0 * 5.0, 48_000.0)
            / amp_at(&x[2_000..12_000], 400.0, 48_000.0)
    };
    assert!(
        ratio(0.0) < 0.5 * ratio(1.0),
        "{} {}",
        ratio(0.0),
        ratio(1.0)
    );
}

#[test]
fn the_strike_position_loses_the_modes_with_a_node_there() {
    let sr = 48_000.0f32;
    let hz = 200.0;
    let level = |position: f32, k: f64| -> f64 {
        let mut tone = bar_tone(3);
        tone.position = 0.0;
        let mut bar = Bar::new(sr);
        bar.set(hz, &tone);
        let mut m = Mallet::new(sr);
        m.start(&StrikeParams {
            period: sr / hz,
            contact_s: 0.0005,
            impulse: 1.0,
            position,
        });
        let x: Vec<f32> = (0..20_000).map(|_| bar.tick(m.sample())).collect();
        amp_at(&x[1_000..9_000], hz as f64 * k, 48_000.0)
    };
    // Struck a half of the way along the length (the comb), the second harmonic is lost.
    let at_end = level(0.0, 2.0);
    let at_middle = level(0.5, 2.0);
    assert!(at_middle < 0.05 * at_end, "{at_middle} {at_end}");
}

#[test]
fn a_harder_mallet_is_shorter_and_has_the_same_impulse() {
    let total = |contact: f32| -> (f32, usize) {
        let mut m = Mallet::new(48_000.0);
        m.start(&StrikeParams {
            period: 200.0,
            contact_s: contact,
            impulse: 2.0,
            position: 0.0,
        });
        let mut sum = 0.0;
        let mut n = 0;
        while m.active() {
            let s = m.sample();
            sum += s;
            if s != 0.0 {
                n += 1;
            }
        }
        (sum, n)
    };
    let (soft, soft_n) = total(0.006);
    let (hard, hard_n) = total(0.0005);
    assert!((soft - 2.0).abs() < 0.05, "{soft}");
    assert!((hard - 2.0).abs() < 0.1, "{hard}");
    assert!(hard_n * 8 < soft_n, "{hard_n} {soft_n}");
}

#[test]
fn the_breath_has_unit_variance_and_is_a_function_of_the_seed() {
    let mut a = Breath::new(48_000.0, 7);
    let mut b = Breath::new(48_000.0, 7);
    let xs: Vec<f32> = (0..96_000).map(|_| a.next_sample()).collect();
    assert!(
        xs.iter()
            .zip((0..96_000).map(|_| b.next_sample()))
            .all(|(x, y)| *x == y)
    );
    let var = xs
        .iter()
        .map(|x| f64::from(*x) * f64::from(*x))
        .sum::<f64>()
        / xs.len() as f64;
    assert!((var - 1.0).abs() < 0.1, "{var}");
    a.set_cutoff(200.0);
    let var2 = (0..96_000)
        .map(|_| f64::from(a.next_sample()).powi(2))
        .sum::<f64>()
        / 96_000.0;
    assert!((var2 - 1.0).abs() < 0.15, "{var2}");
}

#[test]
fn the_friction_takes_up_the_whole_difference_at_rest_and_less_beyond() {
    assert_eq!(bow_friction(0.0, 5.0), 1.0);
    assert!(bow_friction(0.2, 5.0) < bow_friction(0.1, 5.0));
    assert!(bow_friction(5.0, 1.0) < 0.01);
    for returned in [-3.0f32, -0.4, 0.0, 0.5, 2.0] {
        for speed in [-1.0f32, 0.0, 0.3, 1.0] {
            let v = returned + bow_injection(returned, speed, 3.0);
            let (lo, hi) = (returned.min(speed), returned.max(speed));
            assert!(v >= lo - 1e-6 && v <= hi + 1e-6, "{returned} {speed} {v}");
        }
    }
}

fn tone(decay: f32, brightness: f32) -> StringTone {
    StringTone {
        decay_s: decay,
        brightness,
        stiffness: 0.0,
    }
}

/// A blown tube at `hz`: `n` samples of the written value.
fn blown(kind: BoreKind, sr: f32, hz: f32, pressure: f32, n: usize, seed: u64) -> Vec<f32> {
    let mut line = PluckString::new(sr);
    let mut bore = Bore::new(sr);
    bore.start(kind, sr, &mut line, hz, &tone(2.0, 0.6));
    let mut noise = Breath::new(sr, seed);
    (0..n)
        .map(|i| {
            // The breath rises over 40 ms.
            let rise = (i as f32 / (0.04 * sr)).min(1.0);
            let p = pressure * rise;
            bore.tick(
                &mut line,
                BoreDrive::Blown {
                    pressure: p * (1.0 + 0.02 * noise.next_sample()),
                    stiffness: 0.5,
                    noise: 0.01 * p * noise.next_sample(),
                },
            )
        })
        .collect()
}

#[test]
fn a_blown_reed_tube_sounds_at_its_pitch_at_every_sample_rate() {
    for sr in RATES {
        for key in [40, 48, 55, 62, 69, 76, 84] {
            let hz = key_hz(key);
            let n = (1.5 * f64::from(sr)) as usize;
            let x = blown(BoreKind::Reed, sr, hz as f32, 0.7, n, 3);
            let from = (0.4 * f64::from(sr)) as usize;
            let w = &x[from..from + 16_384];
            let level = w.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(level > 0.05, "key {key} at {sr}: silent ({level})");
            assert!(w.iter().all(|s| s.is_finite() && s.abs() <= LOOP_LIMIT));
            let got = fit_hz(w, f64::from(sr), hz);
            let off = cents(got, hz).abs();
            assert!(off < 3.0, "reed key {key} at {sr}: {off:.2} cents");
        }
    }
}

#[test]
fn a_blown_flute_sounds_at_its_pitch_at_every_sample_rate() {
    for sr in RATES {
        for key in [48, 55, 62, 69, 76, 84] {
            let hz = key_hz(key);
            let n = (1.5 * f64::from(sr)) as usize;
            let x = blown(BoreKind::Flute, sr, hz as f32, 0.7, n, 5);
            let from = (0.4 * f64::from(sr)) as usize;
            let w = &x[from..from + 16_384];
            let level = w.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(level > 0.02, "key {key} at {sr}: silent ({level})");
            let got = fit_hz(w, f64::from(sr), hz);
            let off = cents(got, hz).abs();
            assert!(off < 5.0, "flute key {key} at {sr}: {off:.2} cents");
        }
    }
}

#[test]
fn the_breath_pressure_decides_whether_a_reed_sounds() {
    let level = |p: f32| -> f32 {
        let x = blown(BoreKind::Reed, 48_000.0, 220.0, p, 48_000, 1);
        x[24_000..].iter().map(|s| s.abs()).fold(0.0, f32::max)
    };
    assert!(level(0.15) < 0.05, "{}", level(0.15));
    assert!(level(0.8) > 0.2, "{}", level(0.8));
}

#[test]
fn a_bore_driven_linearly_or_bowed_is_tuned_and_bounded() {
    for kind in [BoreKind::Reed, BoreKind::Flute] {
        let sr = 48_000.0f32;
        let hz = 196.0f32;
        let mut line = PluckString::new(sr);
        let mut bore = Bore::new(sr);
        bore.start(kind, sr, &mut line, hz, &tone(3.0, 0.6));
        let mut pick = crate::pluck::Pick::new(sr);
        pick.start(
            &crate::pluck::PickParams {
                period: sr / hz,
                cutoff_hz: 4_000.0,
                position: 0.0,
                level: 0.3,
            },
            9,
        );
        let x: Vec<f32> = (0..48_000)
            .map(|_| bore.tick(&mut line, BoreDrive::Linear(pick.sample())))
            .collect();
        let got = fit_hz(&x[2_000..2_000 + 16_384], 48_000.0, f64::from(hz));
        assert!(cents(got, f64::from(hz)).abs() < 2.0, "{kind:?} {got}");

        let mut line = PluckString::new(sr);
        let mut bore = Bore::new(sr);
        bore.start(kind, sr, &mut line, hz, &tone(3.0, 0.6));
        let y: Vec<f32> = (0..48_000)
            .map(|_| {
                bore.tick(
                    &mut line,
                    BoreDrive::Bowed {
                        speed: 0.3,
                        slope: 3.0,
                    },
                )
            })
            .collect();
        assert!(y.iter().all(|s| s.is_finite() && s.abs() <= LOOP_LIMIT));
    }
}

#[test]
fn a_bore_stays_finite_for_any_drive() {
    for kind in [BoreKind::Reed, BoreKind::Flute] {
        let sr = 44_100.0f32;
        let mut line = PluckString::new(sr);
        let mut bore = Bore::new(sr);
        bore.start(kind, sr, &mut line, 110.0, &tone(60.0, 1.0));
        let mut noise = Breath::new(sr, 1);
        for i in 0..200_000usize {
            let drive = match i / 40_000 {
                0 => BoreDrive::Blown {
                    pressure: 1.0,
                    stiffness: 1.0,
                    noise: noise.next_sample(),
                },
                1 => BoreDrive::Blown {
                    pressure: 0.0,
                    stiffness: 0.0,
                    noise: 0.0,
                },
                2 => BoreDrive::Linear(4.0 * noise.next_sample()),
                3 => BoreDrive::Bowed {
                    speed: 1.0,
                    slope: 1.0,
                },
                _ => BoreDrive::Linear(f32::NAN),
            };
            let v = bore.tick(&mut line, drive);
            assert!(v.is_finite() && v.abs() <= LOOP_LIMIT, "{kind:?} {i} {v}");
        }
    }
}

#[test]
fn a_bar_stays_finite_when_fed_anything() {
    let mut bar = Bar::new(48_000.0);
    bar.set(55.0, &bar_tone(0));
    for i in 0..100_000 {
        let x = match i % 3 {
            0 => 4.0,
            1 => -4.0,
            _ => 0.0,
        };
        assert!(bar.tick(x).is_finite());
    }
    assert!(bar.tick(f32::NAN).is_finite());
    assert!(bar.tick(0.0).is_finite());
}
