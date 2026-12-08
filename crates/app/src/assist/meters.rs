//! The numbers behind the assistant's `meters` and `bounce_report` tools: pure functions over
//! rendered audio, so the same audio reads the same numbers on every run.
//!
//! The loudness numbers are those of the loudness meter device (BS.1770 gating, EBU range, the
//! four-times oversampled true peak), run offline over the stretch. The stereo numbers are
//! the phase meter's definitions taken over the whole stretch instead of a sliding window. The
//! 31 third-octave bands are the average power of the spectrum meter's bands, set against the
//! "Balanced" tonal target of the tonal balance meter.

use atomik_audio_file::AudioData;
use atomik_devices::mastering::loudness::{FLOOR_DB as LOUD_FLOOR, LoudnessMeter};
use atomik_dsp::spectrum::{
    BAND_COUNT, ChannelMode, FLOOR_DB, Settings, Smoothing, Spectrum, Weighting, WindowKind,
};
use atomik_dsp::tonal::{self, REGIONS};
use atomik_render::loudness::{LoudnessReport, measure as measure_loudness};
use atomik_render::zone::{ZoneMetrics, measure_channels};

/// The short-term window of loudness and of PSR, in seconds.
const SHORT_S: f64 = 3.0;
/// The block the loudness meter is fed in, frames.
const BLOCK: usize = 4_096;

/// The tonal comparison of a stretch with the Balanced target.
#[derive(Debug, Clone, PartialEq)]
pub struct Tonal {
    /// The name of the target.
    pub target: &'static str,
    /// Region levels of the stretch, dB (low, low-mid, high-mid, high).
    pub regions: [f32; REGIONS],
    /// Region levels of the target, dB.
    pub target_regions: [f32; REGIONS],
    /// Stretch minus target, dB: positive is too loud.
    pub deviation: [f32; REGIONS],
    /// Whether each region sits inside the range the target accepts.
    pub in_range: [bool; REGIONS],
}

/// What the `meters` tool reads off a stretch of audio.
#[derive(Debug, Clone, PartialEq)]
pub struct MeterReading {
    /// The length of the stretch, seconds.
    pub seconds: f64,
    /// Momentary loudness at the end (400 ms), LUFS.
    pub momentary: Option<f32>,
    /// Short-term loudness at the end (3 s), LUFS.
    pub short_term: Option<f32>,
    /// Gated integrated loudness, LUFS.
    pub integrated: Option<f32>,
    /// Loudness range, LU.
    pub range_lu: Option<f32>,
    /// True peak, dBTP.
    pub true_peak: Option<f32>,
    /// Sample peak, dBFS.
    pub sample_peak: Option<f32>,
    /// True peak minus integrated loudness, dB.
    pub plr: Option<f32>,
    /// True peak of the last 3 s minus the short-term loudness, dB.
    pub psr: Option<f32>,
    /// Crest factor of the stretch: sample peak minus RMS, dB.
    pub dr: Option<f32>,
    /// Left-right correlation, -1 to 1.
    pub correlation: f32,
    /// Side against mid: 0 mono, 0.5 unrelated, 1 opposite polarity.
    pub width: f32,
    /// Balance, -1 left to 1 right.
    pub balance: f32,
    /// The 31 third-octave band levels, dB, normalised to the mix's core energy (`None` for
    /// silence or a stretch under a third of a second).
    pub bands: Option<[f32; BAND_COUNT]>,
    /// The comparison with the tonal target.
    pub tonal: Option<Tonal>,
}

fn lufs(v: f32) -> Option<f32> {
    (v.is_finite() && v > LOUD_FLOOR + 1.0).then_some(v)
}

fn db(linear: f64) -> Option<f32> {
    (linear > 0.0).then(|| (20.0 * linear.log10()) as f32)
}

fn audio(rate: u32, planes: Vec<Vec<f32>>) -> Option<AudioData> {
    AudioData::new(rate, planes).ok()
}

/// The 31 average band levels of a stereo stretch, dB (the spectrum meter's bands, sum of the
/// channels, power-averaged over half-overlapping windows); `None` for a stretch shorter than one
/// window or for silence.
fn band_means(left: &[f32], right: &[f32], rate: u32) -> Option<[f32; BAND_COUNT]> {
    let size = tonal::FFT_SIZE;
    let len = left.len().min(right.len());
    if len < size || rate < 8_000 {
        return None;
    }
    let settings = Settings {
        size,
        window: WindowKind::Hann,
        channel: ChannelMode::Sum,
        bands: true,
        averaging_ms: 0.0,
        hold_ms: 0.0,
        decay_db_per_s: 0.0,
        tilt_db_per_oct: 0.0,
        smoothing: Smoothing::Off,
        weighting: Weighting::Flat,
    };
    let mut spectrum = Spectrum::new();
    let mut power = [0.0f64; BAND_COUNT];
    let mut windows = 0u32;
    let mut at = 0;
    while at + size <= len {
        spectrum.update(
            &left[at..at + size],
            &right[at..at + size],
            size as u64,
            rate as f32,
            &settings,
            0,
        );
        let levels = spectrum.band_levels();
        if levels.iter().any(|v| *v > FLOOR_DB + 50.0) {
            for (p, v) in power.iter_mut().zip(&levels) {
                *p += 10f64.powf(f64::from(*v) / 10.0);
            }
            windows += 1;
        }
        at += size / 2;
    }
    (windows > 0).then(|| {
        std::array::from_fn(|i| (10.0 * (power[i] / f64::from(windows)).max(1e-20).log10()) as f32)
    })
}

/// Reads the meters of a stereo stretch (see the module docs). One channel is read as both.
pub fn meter_reading(left: &[f32], right: &[f32], rate: u32) -> MeterReading {
    let n = left.len().min(right.len());
    let (left, right) = (&left[..n], &right[..n]);
    let seconds = n as f64 / f64::from(rate.max(1));
    // Loudness: momentary, short-term and integrated at the end of the stretch.
    let mut meter = LoudnessMeter::new(f64::from(rate.max(1)));
    for (l, r) in left.chunks(BLOCK).zip(right.chunks(BLOCK)) {
        meter.process(l, r);
    }
    let (momentary, short_term, integrated) = (
        lufs(meter.momentary()),
        lufs(meter.short_term()),
        lufs(meter.integrated()),
    );
    let whole: LoudnessReport = audio(rate, vec![left.to_vec(), right.to_vec()])
        .map(|a| measure_loudness(&a))
        .unwrap_or_default();
    let tail_start = n.saturating_sub((SHORT_S * f64::from(rate)) as usize);
    let tail = audio(
        rate,
        vec![left[tail_start..].to_vec(), right[tail_start..].to_vec()],
    )
    .map(|a| measure_loudness(&a))
    .unwrap_or_default();
    let plr = whole.true_peak_dbtp.zip(integrated).map(|(p, i)| p - i);
    let psr = tail.true_peak_dbtp.zip(short_term).map(|(p, s)| p - s);
    // Levels and stereo statistics over the whole stretch.
    let (mut ll, mut rr, mut lr) = (0.0f64, 0.0f64, 0.0f64);
    for (&l, &r) in left.iter().zip(right) {
        let l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let r = if r.is_finite() { f64::from(r) } else { 0.0 };
        ll += l * l;
        rr += r * r;
        lr += l * r;
    }
    let count = n.max(1) as f64;
    let (ml, mr, mlr) = (ll / count, rr / count, lr / count);
    let silent = ml < 1e-12 || mr < 1e-12;
    let correlation = if silent {
        0.0
    } else {
        (mlr / (ml * mr).sqrt()).clamp(-1.0, 1.0) as f32
    };
    let mid = (0.25 * (ml + mr + 2.0 * mlr)).max(0.0).sqrt();
    let side = (0.25 * (ml + mr - 2.0 * mlr)).max(0.0).sqrt();
    let width = if mid + side <= 1e-9 {
        0.0
    } else {
        (side / (mid + side)) as f32
    };
    let (rl, rrms) = (ml.sqrt(), mr.sqrt());
    let balance = if rl + rrms <= 1e-9 {
        0.0
    } else {
        ((rrms - rl) / (rrms + rl)) as f32
    };
    let rms = ((ml + mr) / 2.0).sqrt();
    let dr = whole
        .sample_peak_dbfs
        .zip(db(rms))
        .map(|(peak, rms)| peak - rms);
    let bands = band_means(left, right, rate).and_then(|b| tonal::normalise(&b));
    let target = tonal::builtin(0);
    let tonal = bands.and_then(|b| {
        let reading = tonal::compare(&b, &target)?;
        Some(Tonal {
            target: tonal::BUILTIN_NAMES[0],
            regions: reading.regions,
            target_regions: reading.target_regions,
            deviation: reading.deviation,
            in_range: std::array::from_fn(|r| reading.in_range(&target, r)),
        })
    });
    MeterReading {
        seconds,
        momentary,
        short_term,
        integrated,
        range_lu: whole.range_lu,
        true_peak: whole.true_peak_dbtp,
        sample_peak: whole.sample_peak_dbfs,
        plr,
        psr,
        dr,
        correlation,
        width,
        balance,
        bands,
        tonal,
    }
}

/// The levels of a bounce.
#[derive(Debug, Clone, PartialEq)]
pub struct BounceLevels {
    /// Sample peak, dBFS.
    pub peak: Option<f32>,
    /// RMS over all channels, dBFS.
    pub rms: Option<f32>,
    /// Samples at or over full scale.
    pub clipped: usize,
    /// Samples that are not numbers.
    pub non_finite: usize,
    /// The largest DC offset of a channel.
    pub dc: f32,
    /// Stretches of at least 50 ms under -80 dBFS (the mono mix, 10 ms windows).
    pub silences: usize,
}

/// What `bounce_report` says about a render: the numbers of the bounce report, without a file.
#[derive(Debug, Clone, PartialEq)]
pub struct BounceReading {
    /// The sample rate.
    pub rate: u32,
    /// The number of channels.
    pub channels: usize,
    /// Length, seconds.
    pub seconds: f64,
    /// Peaks, RMS, clipping.
    pub levels: BounceLevels,
    /// Integrated loudness, range and peaks.
    pub loudness: LoudnessReport,
    /// The decision-zone attributes.
    pub zone: ZoneMetrics,
}

/// The bounce report of `channels` (planes of samples).
pub fn bounce_reading(channels: &[Vec<f32>], rate: u32) -> BounceReading {
    let n = channels.iter().map(Vec::len).min().unwrap_or(0);
    let planes: Vec<Vec<f32>> = channels.iter().map(|c| c[..n].to_vec()).collect();
    let mut peak = 0.0f64;
    let (mut sum2, mut clipped, mut bad) = (0.0f64, 0usize, 0usize);
    let mut dc = 0.0f64;
    for plane in &planes {
        let mut sum = 0.0f64;
        for &s in plane {
            if !s.is_finite() {
                bad += 1;
                continue;
            }
            let x = f64::from(s);
            peak = peak.max(x.abs());
            sum2 += x * x;
            sum += x;
            if x.abs() >= 1.0 {
                clipped += 1;
            }
        }
        dc = dc.max((sum / n.max(1) as f64).abs());
    }
    let total = (n * planes.len()).max(1) as f64;
    let rms = (sum2 / total).sqrt();
    // Silent stretches of the mono mix: 10 ms windows under -80 dBFS, at least 5 in a row.
    let window = ((f64::from(rate) * 0.01) as usize).max(1);
    let mut silences = 0usize;
    let mut run = 0usize;
    for start in (0..n).step_by(window) {
        let end = (start + window).min(n);
        let mut e = 0.0f64;
        for plane in &planes {
            for &s in &plane[start..end] {
                if s.is_finite() {
                    e += f64::from(s) * f64::from(s);
                }
            }
        }
        let level = (e / ((end - start) * planes.len().max(1)) as f64).sqrt();
        if level < 1e-4 {
            run += 1;
        } else {
            if run >= 5 {
                silences += 1;
            }
            run = 0;
        }
    }
    if run >= 5 {
        silences += 1;
    }
    let loudness = audio(rate, planes.clone())
        .map(|a| measure_loudness(&a))
        .unwrap_or_default();
    BounceReading {
        rate,
        channels: planes.len(),
        seconds: n as f64 / f64::from(rate.max(1)),
        levels: BounceLevels {
            peak: db(peak),
            rms: db(rms),
            clipped,
            non_finite: bad,
            dc: dc as f32,
            silences,
        },
        loudness,
        zone: measure_channels(&planes, rate),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, hz: f32, seconds: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn a_mono_sine_reads_mono_and_its_loudness_is_deterministic() {
        let s = sine(48_000, 1_000.0, 4.0, 0.5);
        let a = meter_reading(&s, &s, 48_000);
        let b = meter_reading(&s, &s, 48_000);
        assert_eq!(a, b, "the same audio reads the same numbers");
        assert!((a.correlation - 1.0).abs() < 1e-4);
        assert!(a.width < 1e-3 && a.balance.abs() < 1e-4);
        let i = a.integrated.expect("loudness");
        assert!((-12.0..-5.0).contains(&i), "{i}");
        assert!(a.bands.is_some() && a.tonal.is_some());
    }

    #[test]
    fn opposite_polarity_reads_a_full_width_and_silence_reads_nothing() {
        let s = sine(48_000, 220.0, 1.0, 0.5);
        let inv: Vec<f32> = s.iter().map(|x| -x).collect();
        let a = meter_reading(&s, &inv, 48_000);
        assert!(a.correlation < -0.99 && a.width > 0.99);
        let z = vec![0.0f32; 48_000];
        let q = meter_reading(&z, &z, 48_000);
        assert!(q.integrated.is_none() && q.true_peak.is_none() && q.bands.is_none());
        assert_eq!(q.correlation, 0.0);
    }

    #[test]
    fn the_bounce_report_counts_clipping_and_silence() {
        let mut s = sine(48_000, 100.0, 1.0, 1.0);
        s.extend(vec![0.0; 48_000]);
        let r = bounce_reading(&[s.clone(), s], 48_000);
        assert_eq!(r.channels, 2);
        assert!((r.seconds - 2.0).abs() < 1e-9);
        assert!(r.levels.clipped > 0);
        assert_eq!(r.levels.silences, 1);
        assert!(r.loudness.integrated_lufs.is_some());
    }
}
