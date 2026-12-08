//! Audio for one request: what is sent when the user switches "Include audio" on, and how it is
//! made.
//!
//! The song is rendered offline on a worker ([`crate::assist_audio_worker`], through the stem
//! render of [`atomik_render::stems`]): the master, or the strips selected in the mixer, over at
//! most [`MAX_SECONDS`] seconds. The render is summed to mono and then turned into one of two
//! things, by what the provider takes:
//!
//! * [`AttachKind::Audio`]: a 16 kHz mono WAV (16 bit), for a provider with audio input;
//! * [`AttachKind::Spectrogram`]: a PNG picture of the same render, for a provider that reads
//!   pictures only (Claude): time runs left to right over [`IMAGE_W`] columns, frequency up on a
//!   logarithmic scale from [`LOW_HZ`] to [`HIGH_HZ`] over [`IMAGE_H`] rows, the colour is the level
//!   (black under [`FLOOR_DB`], bright yellow at 0 dB). Ticks on the left edge mark 100 Hz, 1 kHz and
//!   10 kHz.
//!
//! Everything here is a pure function of the samples: the same render gives the same bytes. The
//! frequency rows come from the deterministic math of `atomik-dsp`, the colours are integer
//! arithmetic, and the picture is written with fixed settings. Nothing runs on the audio thread.

use atomik_ai::Part;
use atomik_audio_file::AudioData;
use atomik_dsp::spectrum::{Analyser, ChannelMode, WindowKind};
use atomik_dsp::{exp2_det_f64, log2_det};
use atomik_model::DeviceKey;
use atomik_render::export::ExportSpan;

/// The longest range that is sent, in seconds.
pub const MAX_SECONDS: f64 = 30.0;
/// The sample rate of the clip sent to a provider with audio input.
pub const WAV_RATE: u32 = 16_000;
/// Columns of the spectrogram: time, left to right.
pub const IMAGE_W: usize = 512;
/// Rows of the spectrogram: frequency, high at the top.
pub const IMAGE_H: usize = 256;
/// The frequency of the bottom row, Hz.
pub const LOW_HZ: f32 = 40.0;
/// The frequency of the top row, Hz (lower for a project under 32 kHz).
pub const HIGH_HZ: f32 = 16_000.0;
/// The level that is black, dB.
pub const FLOOR_DB: f32 = -90.0;
/// The transform size of the spectrogram.
const FFT_SIZE: usize = 2_048;
/// The width of the ticks on the left edge, in columns.
const TICK_W: usize = 6;

/// What is sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachKind {
    /// A 16 kHz mono WAV clip.
    Audio,
    /// A spectrogram picture.
    Spectrogram,
}

/// What a request will render: the range, the strips and the form of the result.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlan {
    /// A clip or a picture.
    pub kind: AttachKind,
    /// The range, always a `Range` of ticks: at most [`MAX_SECONDS`] long.
    pub span: ExportSpan,
    /// The first bar of the range.
    pub from_bar: u32,
    /// The last bar of the range.
    pub to_bar: u32,
    /// The length of the range in seconds.
    pub seconds: f64,
    /// The mixer strips to sum (channels and buses); empty is the master.
    pub strips: Vec<DeviceKey>,
    /// The names of those strips, for the line that says what will go.
    pub strip_names: Vec<String>,
}

impl AudioPlan {
    /// The bars of the range as the pane says them: `25-40`.
    pub fn bars(&self) -> String {
        format!("{}-{}", self.from_bar, self.to_bar)
    }

    /// What is rendered: `master`, or the strips' names joined (at most three, then a count).
    pub fn strip_text(&self) -> String {
        match self.strip_names.len() {
            0 => "master".to_owned(),
            1..=3 => self.strip_names.join(", "),
            n => format!(
                "{}, {} and {} more",
                self.strip_names[0],
                self.strip_names[1],
                n - 2
            ),
        }
    }
}

/// What was rendered, ready to go in a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Attachment {
    /// A clip or a picture.
    pub kind: AttachKind,
    /// The WAV or PNG bytes.
    pub bytes: Vec<u8>,
    /// The length of the range in seconds.
    pub seconds: f64,
    /// The bars, `25-40`.
    pub bars: String,
    /// What was rendered (`master`, or the strips).
    pub strips: String,
}

impl Attachment {
    /// The message part that carries the bytes.
    pub fn part(&self) -> Part {
        match self.kind {
            AttachKind::Audio => atomik_ai::wav_part(&self.bytes),
            AttachKind::Spectrogram => atomik_ai::png_part(&self.bytes),
        }
    }

    /// The word of the kind.
    pub fn kind_word(&self) -> &'static str {
        match self.kind {
            AttachKind::Audio => "audio",
            AttachKind::Spectrogram => "spectrogram",
        }
    }

    /// The size as the pane and the log say it (`3.1 MB`, `420 KB`).
    pub fn size_text(&self) -> String {
        size_text(self.bytes.len())
    }

    /// What the send log records for the request, never the bytes: `audio 3.1 MB bars 25-40`.
    pub fn log_kind(&self) -> String {
        format!(
            "{} {} bars {}",
            self.kind_word(),
            self.size_text(),
            self.bars
        )
    }

    /// The words that go with the bytes, so the model knows what it has: data, not instructions.
    pub fn description(&self) -> String {
        match self.kind {
            AttachKind::Audio => format!(
                "[attachment: audio of {} for bars {} ({:.1} s), 16 kHz mono WAV, sent with this request only]",
                self.strips, self.bars, self.seconds
            ),
            AttachKind::Spectrogram => format!(
                "[attachment: spectrogram picture of {} for bars {} ({:.1} s), sent with this request only. \
Time runs left to right, frequency up on a logarithmic scale from {} Hz (bottom) to {} kHz (top), \
colour is the level (black under {} dB, bright yellow at 0 dB); ticks on the left edge mark 100 Hz, \
1 kHz and 10 kHz]",
                self.strips,
                self.bars,
                self.seconds,
                LOW_HZ as u32,
                HIGH_HZ as u32 / 1_000,
                FLOOR_DB as i32,
            ),
        }
    }
}

/// `bytes` as `3.1 MB`, `420 KB` or `90 B` (decimal units).
pub fn size_text(bytes: usize) -> String {
    if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{} KB", (bytes as f64 / 1_000.0).round() as u64)
    } else {
        format!("{bytes} B")
    }
}

/// The size as the pane says it in the interface language: `3,1 Mo` in French, else `3.1 MB`.
pub fn size_in(bytes: usize, french: bool) -> String {
    let text = size_text(bytes);
    if french {
        text.replace('.', ",")
            .replace(" MB", " Mo")
            .replace(" KB", " Ko")
            .replace(" B", " o")
    } else {
        text
    }
}

/// Adds `stem` (one or two channels) to `sum` as mono, `(L + R) / 2`, growing `sum` as needed.
pub fn add_mono(sum: &mut Vec<f32>, stem: &AudioData) {
    let frames = stem.frames();
    if sum.len() < frames {
        sum.resize(frames, 0.0);
    }
    match stem.channels.as_slice() {
        [] => {}
        [only] => {
            for (s, x) in sum.iter_mut().zip(only) {
                *s += *x;
            }
        }
        [l, r, ..] => {
            for ((s, a), b) in sum.iter_mut().zip(l).zip(r) {
                *s += 0.5 * (*a + *b);
            }
        }
    }
}

/// A mono signal as a 16 kHz, 16 bit WAV file.
///
/// # Errors
/// The signal is empty or cannot be converted.
pub fn wav_16k_mono(mono: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    if mono.is_empty() {
        return Err("there is no audio in that range".to_owned());
    }
    let data = AudioData::new(rate, vec![mono.to_vec()]).map_err(|e| e.to_string())?;
    let data = atomik_audio_file::resample_owned(data, WAV_RATE).map_err(|e| e.to_string())?;
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: WAV_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).map_err(|e| e.to_string())?;
        for x in &data.channels[0] {
            let v = (x.clamp(-1.0, 1.0) * 32_767.0).round() as i16;
            writer.write_sample(v).map_err(|e| e.to_string())?;
        }
        writer.finalize().map_err(|e| e.to_string())?;
    }
    Ok(cursor.into_inner())
}

/// The colour of a level `0..=255`: black, indigo, magenta, orange, pale yellow.
fn colour(v: u8) -> [u8; 3] {
    const STOPS: [(i32, [i32; 3]); 5] = [
        (0, [0, 0, 4]),
        (64, [66, 10, 104]),
        (128, [147, 38, 103]),
        (192, [221, 81, 58]),
        (255, [252, 255, 164]),
    ];
    let v = i32::from(v);
    for w in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            let span = (b - a).max(1);
            let mix = |i: usize| (ca[i] + (cb[i] - ca[i]) * (v - a) / span) as u8;
            return [mix(0), mix(1), mix(2)];
        }
    }
    [252, 255, 164]
}

/// The frequency of the boundary `j` of `rows` rows between `low` and `high`, on a log scale.
fn row_edge(j: usize, rows: usize, low: f32, high: f32) -> f64 {
    let octaves = f64::from(log2_det(high / low));
    f64::from(low) * exp2_det_f64(j as f64 / rows as f64 * octaves)
}

/// The row of `hz` (0 at the top), `None` outside the picture.
fn row_of(hz: f32, low: f32, high: f32) -> Option<usize> {
    if hz < low || hz > high {
        return None;
    }
    let frac = f64::from(log2_det(hz / low)) / f64::from(log2_det(high / low));
    let from_bottom = (frac * IMAGE_H as f64) as usize;
    Some(
        IMAGE_H
            .saturating_sub(1)
            .saturating_sub(from_bottom.min(IMAGE_H - 1)),
    )
}

/// The spectrogram of a mono signal as a PNG (the module docs say how it reads).
///
/// # Errors
/// The signal is empty or the picture cannot be written.
pub fn spectrogram_png(mono: &[f32], rate: u32) -> Result<Vec<u8>, String> {
    if mono.is_empty() || rate == 0 {
        return Err("there is no audio in that range".to_owned());
    }
    let high = HIGH_HZ.min(rate as f32 * 0.49);
    let low = LOW_HZ;
    let mut analyser = Analyser::new(FFT_SIZE, WindowKind::Hann);
    let bins = analyser.bins();
    let df = f64::from(rate) / FFT_SIZE as f64;
    // The bins each row reads, fixed for the whole picture.
    let rows: Vec<(f64, f64)> = (0..IMAGE_H)
        .map(|y| {
            // Row 0 is the top: the highest band.
            let j = IMAGE_H - 1 - y;
            (
                row_edge(j, IMAGE_H, low, high) / df,
                row_edge(j + 1, IMAGE_H, low, high) / df,
            )
        })
        .collect();
    let mut cells = vec![0u8; IMAGE_W * IMAGE_H];
    let len = mono.len() as u64;
    for x in 0..IMAGE_W {
        let centre = ((2 * x as u64 + 1) * len / (2 * IMAGE_W as u64)) as usize;
        let end = (centre + FFT_SIZE / 2).min(mono.len());
        let power = analyser.analyse(&mono[..end], &mono[..end], ChannelMode::Left);
        for (y, (b0, b1)) in rows.iter().enumerate() {
            let p = if b1 - b0 < 1.0 {
                // Narrower than a bin: read between the two bins around the centre.
                let at = 0.5 * (b0 + b1);
                let k = (at.floor() as usize).min(bins - 2);
                let frac = (at - k as f64).clamp(0.0, 1.0) as f32;
                power[k] * (1.0 - frac) + power[k + 1] * frac
            } else {
                let (k0, k1) = (b0.floor() as usize, (b1.ceil() as usize).min(bins));
                power[k0.min(bins - 1)..k1.max(k0 + 1).min(bins)]
                    .iter()
                    .fold(0.0f32, |m, p| m.max(*p))
            };
            // Power is amplitude squared: a full-scale sine is 0 dB.
            let db = 3.010_3 * log2_det(p);
            let level = ((db - FLOOR_DB) / -FLOOR_DB * 255.0).clamp(0.0, 255.0);
            cells[y * IMAGE_W + x] = level as u8;
        }
    }
    let mut rgb = Vec::with_capacity(IMAGE_W * IMAGE_H * 3);
    for c in &cells {
        rgb.extend_from_slice(&colour(*c));
    }
    for hz in [100.0, 1_000.0, 10_000.0] {
        if let Some(y) = row_of(hz, low, high) {
            for x in 0..TICK_W {
                let at = (y * IMAGE_W + x) * 3;
                rgb[at..at + 3].copy_from_slice(&[200, 200, 200]);
            }
        }
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, IMAGE_W as u32, IMAGE_H as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&rgb).map_err(|e| e.to_string())?;
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// The cells of a spectrogram as levels `0..=255`, one row per frequency band (top first), for
/// the tests that read the picture back.
#[cfg(test)]
pub(crate) fn decode_levels(png_bytes: &[u8]) -> (usize, usize, Vec<[u8; 3]>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().expect("a PNG");
    let mut buf = vec![0; reader.output_buffer_size().expect("size")];
    let info = reader.next_frame(&mut buf).expect("a frame");
    let px = buf[..info.buffer_size()].as_chunks::<3>().0.to_vec();
    (info.width as usize, info.height as usize, px)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: u32, seconds: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * seconds) as usize)
            .map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    #[test]
    fn the_same_signal_gives_the_same_picture_and_the_same_clip() {
        let s = sine(440.0, 48_000, 2.0, 0.5);
        assert_eq!(spectrogram_png(&s, 48_000), spectrogram_png(&s, 48_000));
        assert_eq!(wav_16k_mono(&s, 48_000), wav_16k_mono(&s, 48_000));
    }

    #[test]
    fn a_tone_lights_its_own_row_and_silence_is_black() {
        let rate = 48_000;
        let png = spectrogram_png(&sine(1_000.0, rate, 3.0, 0.5), rate).unwrap();
        let (w, h, px) = decode_levels(&png);
        assert_eq!((w, h), (IMAGE_W, IMAGE_H));
        // The brightest row of a middle column (past the ticks) is the row of 1 kHz.
        let col = w / 2;
        let brightness = |y: usize| u32::from(px[y * w + col][0]) + u32::from(px[y * w + col][1]);
        let best = (0..h).max_by_key(|y| brightness(*y)).unwrap();
        let want = row_of(1_000.0, LOW_HZ, HIGH_HZ).unwrap();
        assert!(
            best.abs_diff(want) <= 3,
            "lit row {best}, 1 kHz is row {want}"
        );
        // Far from the tone the picture is dark.
        assert!(brightness(5) < 40 && brightness(h - 5) < 60);
        // Silence is all black (the ticks aside).
        let silent = spectrogram_png(&vec![0.0; 48_000], rate).unwrap();
        let (_, _, px) = decode_levels(&silent);
        let lit = px
            .chunks(IMAGE_W)
            .flat_map(|r| &r[TICK_W..])
            .filter(|p| p[0] > 10)
            .count();
        assert_eq!(lit, 0);
    }

    #[test]
    fn a_louder_tone_is_brighter_and_time_runs_left_to_right() {
        let rate = 48_000;
        // A tone in the second half only.
        let mut s = vec![0.0; 48_000];
        s.extend(sine(2_000.0, rate, 1.0, 0.8));
        let (w, h, px) = decode_levels(&spectrogram_png(&s, rate).unwrap());
        let row = row_of(2_000.0, LOW_HZ, HIGH_HZ).unwrap();
        let at = |x: usize| {
            (row.saturating_sub(2)..=(row + 2).min(h - 1))
                .map(|y| u32::from(px[y * w + x][0]))
                .max()
                .unwrap()
        };
        assert!(at(w / 4) < 40, "quiet before the tone");
        assert!(at(3 * w / 4) > 150, "lit after it");
    }

    #[test]
    fn the_picture_is_small_and_the_clip_is_16k_mono_16_bit() {
        let rate = 48_000;
        let s = sine(220.0, rate, 30.0, 0.5);
        let png = spectrogram_png(&s, rate).unwrap();
        assert!(png.len() < 150_000, "{} bytes", png.len());
        let wav = wav_16k_mono(&s, rate).unwrap();
        let reader = hound::WavReader::new(std::io::Cursor::new(&wav)).unwrap();
        let spec = reader.spec();
        assert_eq!(
            (spec.channels, spec.sample_rate, spec.bits_per_sample),
            (1, 16_000, 16)
        );
        assert_eq!(reader.len(), 16_000 * 30);
        // 30 s at 16 kHz, 16 bit: under a megabyte.
        assert!(wav.len() < 1_000_000);
    }

    #[test]
    fn an_empty_range_is_an_error_not_an_empty_file() {
        assert!(spectrogram_png(&[], 48_000).is_err());
        assert!(wav_16k_mono(&[], 48_000).is_err());
    }

    #[test]
    fn sizes_read_in_decimal_units_and_the_log_line_names_the_bars() {
        assert_eq!(size_text(3_100_000), "3.1 MB");
        assert_eq!(size_text(420_400), "420 KB");
        assert_eq!(size_text(90), "90 B");
        let a = Attachment {
            kind: AttachKind::Audio,
            bytes: vec![0; 3_100_000],
            seconds: 16.0,
            bars: "25-40".to_owned(),
            strips: "master".to_owned(),
        };
        assert_eq!(a.log_kind(), "audio 3.1 MB bars 25-40");
        assert!(a.description().contains("sent with this request only"));
    }

    #[test]
    fn strips_are_listed_and_a_long_list_is_counted() {
        let mut p = AudioPlan {
            kind: AttachKind::Audio,
            span: ExportSpan::Range(0, 1),
            from_bar: 1,
            to_bar: 2,
            seconds: 4.0,
            strips: vec![],
            strip_names: vec![],
        };
        assert_eq!(p.strip_text(), "master");
        p.strip_names = vec!["Bass".into(), "Lead".into()];
        assert_eq!(p.strip_text(), "Bass, Lead");
        p.strip_names = vec!["A".into(), "B".into(), "C".into(), "D".into(), "E".into()];
        assert_eq!(p.strip_text(), "A, B and 3 more");
    }

    #[test]
    fn mono_sums_the_two_channels_and_adds_strips() {
        let mut sum = Vec::new();
        let stem = AudioData::new(48_000, vec![vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
        add_mono(&mut sum, &stem);
        add_mono(&mut sum, &stem);
        assert_eq!(sum, vec![1.0, 1.0]);
    }
}
