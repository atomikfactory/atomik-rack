//! The numbers of a song over a range of bars, for comparing it with another version of itself
//! (the assistant's before and after of a proposal).
//!
//! [`measure_song`] renders the master and the strips it is asked for as stems
//! ([`crate::stems`]), by the same deterministic pass that exports the stems, and keeps, as each
//! pass ends, a few numbers per stem and drops the audio:
//!
//! * every strip: its level (RMS over the parts that are not silent, dBFS) and its peak, as the
//!   mix check reads them ([`atomik_dsp::mixcheck::measure`]);
//! * the master and the strips asked for: the levels of the 31 one-third-octave bands, the power
//!   mean over the range (20 Hz to 20 kHz, the bands of the spectrum meter);
//! * the master only: the loudness report of an export (integrated loudness, loudness range, true
//!   peak) and the correlation and the width of the whole range;
//! * the channels asked for masking: their band maps ([`atomik_dsp::masking`]).
//!
//! The same range of two documents gives numbers that can be subtracted. Nothing here depends on
//! a clock or on the machine: the same document gives the same numbers.

use crate::RenderError;
use crate::export::ExportSpan;
use crate::loudness::{LoudnessReport, measure as measure_loudness};
use crate::plugin_pass::RenderControl;
use crate::project::{PluginBounce, ProjectOptions};
use crate::stems::{Stem, StemRequest, StemStrip, render_stems};
use atomik_device_sdk::Registry;
use atomik_dsp::masking::{BandMap, SILENT_DB, analyse, db_to_power, power_to_db};
use atomik_dsp::mixcheck::{amp_db, measure as measure_signal};
use atomik_dsp::spectrum::{
    BAND_COUNT, ChannelMode, FLOOR_DB, Settings, Smoothing, Spectrum, Weighting, WindowKind,
};
use atomik_model::{DeviceKey, RackDoc, StemKind, StemSource, stem_sources};
use std::path::Path;

/// The size of the transform the band levels are read with.
const BAND_FFT: usize = 16_384;

/// What to read.
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureRequest {
    /// The range of the song.
    pub span: ExportSpan,
    /// The strips (channels, buses, returns) to read the 31 band levels of, besides the master,
    /// which is always read. A key the song does not have is skipped.
    pub strips: Vec<DeviceKey>,
    /// The channels to take a band map of, for the masking score. A key the song does not have is
    /// skipped.
    pub masking: Vec<DeviceKey>,
}

/// One strip, read.
#[derive(Debug, Clone, PartialEq)]
pub struct StripReading {
    /// The strip.
    pub source: StemSource,
    /// Its level, dBFS RMS over the parts that are not silent ([`SILENT_DB`] when all are).
    pub rms_db: f32,
    /// Its highest sample, dBFS.
    pub peak_db: f32,
    /// The 31 band levels, dB, when asked for ([`SILENT_DB`] for a band with nothing in it).
    pub bands: Option<[f32; BAND_COUNT]>,
    /// The band map, when asked for.
    pub map: Option<BandMap>,
}

/// The master, read.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MasterReading {
    /// Integrated loudness, loudness range and peaks of the range, as an export reports them.
    pub loudness: LoudnessReport,
    /// The correlation of the left and right channels over the range, -1 to 1 (0 for silence).
    pub correlation: f32,
    /// The width, 0 (mono) to 1 (opposite polarity); 0 for silence.
    pub width: f32,
}

/// What a read measured.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// The sample rate of the project.
    pub rate: u32,
    /// Frames of the range.
    pub frames: u64,
    /// The strips that were read, in console order (the master last).
    pub strips: Vec<StripReading>,
    /// The master, when the song has one.
    pub master: Option<MasterReading>,
}

impl Measurement {
    /// The reading of the strip with this key.
    pub fn strip(&self, key: &DeviceKey) -> Option<&StripReading> {
        self.strips.iter().find(|s| &s.source.key == key)
    }

    /// The master's strip reading.
    pub fn master_strip(&self) -> Option<&StripReading> {
        self.strips
            .iter()
            .find(|s| s.source.kind == StemKind::Master)
    }
}

/// The correlation and the width of a stereo signal over its whole length (the sums run in `f64`
/// in order).
pub fn stereo_stats(left: &[f32], right: &[f32]) -> (f32, f32) {
    let (mut ll, mut rr, mut lr) = (0.0f64, 0.0f64, 0.0f64);
    for (&l, &r) in left.iter().zip(right) {
        let l = if l.is_finite() { f64::from(l) } else { 0.0 };
        let r = if r.is_finite() { f64::from(r) } else { 0.0 };
        ll += l * l;
        rr += r * r;
        lr += l * r;
    }
    const SILENT: f64 = 1e-12;
    let correlation = if ll < SILENT || rr < SILENT {
        0.0
    } else {
        (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0) as f32
    };
    let mid = (0.25 * (ll + rr + 2.0 * lr)).max(0.0).sqrt();
    let side = (0.25 * (ll + rr - 2.0 * lr)).max(0.0).sqrt();
    let width = if mid + side <= 1e-9 {
        0.0
    } else {
        (side / (mid + side)) as f32
    };
    (correlation, width)
}

/// The 31 band levels of a stereo signal: the power mean of its half-overlapping windows of
/// [`BAND_FFT`] frames, summed over left and right (a signal shorter than a window is read as it
/// is, padded with silence). A band with no power reads [`SILENT_DB`].
pub fn mean_band_levels(left: &[f32], right: &[f32], rate: f32) -> [f32; BAND_COUNT] {
    let len = left.len().min(right.len());
    let settings = Settings {
        size: BAND_FFT,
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
    let mut feed = |l: &[f32], r: &[f32]| {
        spectrum.update(l, r, BAND_FFT as u64, rate, &settings, 0);
        let levels = spectrum.band_levels();
        if levels.iter().any(|v| *v > FLOOR_DB + 50.0) {
            for (p, v) in power.iter_mut().zip(&levels) {
                *p += db_to_power(*v);
            }
            windows += 1;
        }
    };
    if len < BAND_FFT {
        let mut l = left[..len].to_vec();
        let mut r = right[..len].to_vec();
        l.resize(BAND_FFT, 0.0);
        r.resize(BAND_FFT, 0.0);
        feed(&l, &r);
    } else {
        let hop = BAND_FFT / 2;
        let mut at = 0;
        while at + BAND_FFT <= len {
            feed(&left[at..at + BAND_FFT], &right[at..at + BAND_FFT]);
            at += hop;
        }
    }
    if windows == 0 {
        return [SILENT_DB; BAND_COUNT];
    }
    std::array::from_fn(|i| power_to_db(power[i] / f64::from(windows)).max(SILENT_DB))
}

/// Renders the master and the strips of `request` over its range and reads them (see the module
/// docs). A stopped render returns `None`. `bundle_root` is the folder the project's audio lives
/// in, as for a bounce.
///
/// # Errors
/// The range is empty or out of range, or the bounce of the document fails.
pub fn measure_song(
    doc: &RackDoc,
    registry: &Registry,
    (options, bundle_root): (&ProjectOptions, Option<&Path>),
    plugins: &mut PluginBounce<'_>,
    request: &MeasureRequest,
    control: RenderControl<'_>,
) -> Result<Option<Measurement>, RenderError> {
    let sources: Vec<StemSource> = stem_sources(doc, registry)
        .into_iter()
        .filter(|s| {
            s.kind == StemKind::Master
                || request.strips.contains(&s.key)
                || request.masking.contains(&s.key)
        })
        .collect();
    let stems = StemRequest {
        span: request.span,
        tail_seconds: 0.0,
        strip: StemStrip::Full,
        sources,
    };
    let rate = doc.sample_rate;
    let mut readings: Vec<(usize, StripReading)> = Vec::new();
    let mut master = None;
    let mut take = |stem: Stem| {
        let planes = &stem.audio.channels;
        let left = &planes[0];
        let right = planes.get(1).map_or(&[][..], Vec::as_slice);
        let stats = measure_signal(left, right, stem.audio.sample_rate);
        let is_master = stem.source.kind == StemKind::Master;
        let wants_bands = is_master || request.strips.contains(&stem.source.key);
        let right_or_left = if right.is_empty() { left } else { right };
        let bands = wants_bands
            .then(|| mean_band_levels(left, right_or_left, stem.audio.sample_rate as f32));
        let map = (stem.source.kind == StemKind::Channel
            && request.masking.contains(&stem.source.key))
        .then(|| analyse(left, right, stem.audio.sample_rate));
        if is_master {
            let (correlation, width) = stereo_stats(left, right_or_left);
            master = Some(MasterReading {
                loudness: measure_loudness(&stem.audio),
                correlation,
                width,
            });
        }
        readings.push((
            stem.index,
            StripReading {
                source: stem.source,
                rms_db: stats.rms_db,
                peak_db: amp_db(stats.peak),
                bands,
                map,
            },
        ));
        Ok(())
    };
    let done = render_stems(
        doc,
        registry,
        (options, bundle_root),
        plugins,
        &stems,
        (control, &mut take),
    )?;
    let Some(rendered) = done else {
        return Ok(None);
    };
    readings.sort_by_key(|(i, _)| *i);
    Ok(Some(Measurement {
        rate,
        frames: rendered.span_frames,
        strips: readings.into_iter().map(|(_, r)| r).collect(),
        master,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, amp: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (2.0 * std::f32::consts::PI * hz * i as f32 / 48_000.0).sin())
            .collect()
    }

    #[test]
    fn identical_channels_are_correlated_and_have_no_width() {
        let s = sine(440.0, 0.5, 48_000);
        let (c, w) = stereo_stats(&s, &s);
        assert!((c - 1.0).abs() < 1e-5, "{c}");
        assert!(w < 1e-3, "{w}");
    }

    #[test]
    fn opposite_channels_are_anti_correlated_and_all_side() {
        let s = sine(440.0, 0.5, 48_000);
        let n: Vec<f32> = s.iter().map(|x| -x).collect();
        let (c, w) = stereo_stats(&s, &n);
        assert!((c + 1.0).abs() < 1e-5, "{c}");
        assert!((w - 1.0).abs() < 1e-3, "{w}");
    }

    #[test]
    fn silence_has_neither() {
        let z = vec![0.0f32; 1_000];
        assert_eq!(stereo_stats(&z, &z), (0.0, 0.0));
        assert_eq!(mean_band_levels(&z, &z, 48_000.0), [SILENT_DB; BAND_COUNT]);
    }

    #[test]
    fn a_sine_peaks_in_its_band_and_halving_it_lowers_every_band_six_db() {
        let loud = sine(1_000.0, 0.5, 48_000);
        let soft: Vec<f32> = loud.iter().map(|x| x * 0.5).collect();
        let a = mean_band_levels(&loud, &loud, 48_000.0);
        let b = mean_band_levels(&soft, &soft, 48_000.0);
        let top = a
            .iter()
            .enumerate()
            .max_by(|x, y| x.1.total_cmp(y.1))
            .map(|(i, _)| i)
            .unwrap();
        assert_eq!(atomik_dsp::spectrum::BAND_LABELS[top], 1_000.0);
        assert!(
            (a[top] - b[top] - 6.02).abs() < 0.1,
            "{} {}",
            a[top],
            b[top]
        );
    }

    #[test]
    fn the_same_signal_reads_the_same() {
        let s = sine(220.0, 0.4, 40_000);
        assert_eq!(
            mean_band_levels(&s, &s, 48_000.0),
            mean_band_levels(&s, &s, 48_000.0)
        );
    }
}
