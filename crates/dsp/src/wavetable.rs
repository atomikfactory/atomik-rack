//! Band-limited wavetables: a factory bank generated in code, played without aliasing.
//!
//! * **Tables.** [`TABLE_COUNT`] tables of [`FRAMES`] frames each. Every frame is one cycle of a
//!   waveform, defined by its harmonics (amplitude and phase of each sine, up to
//!   [`MAX_HARMONICS`]): the additive families (saw to square, pulse width, sine to saw, hollow,
//!   triangle to saw, vowels, a resonant sweep, a drawbar organ, seeded random spectra) are written
//!   down directly, the others (hard-sync sweep, two phase-modulation families) are drawn in the
//!   time domain and read back with a forward FFT. Nothing is read from a file: the bank is plain
//!   arithmetic, so it is bit-identical on every platform (the twiddles use [`sin_cycles`], the
//!   formant curves [`exp2_det_f64`], the random spectra the seeded [`Rng`]).
//! * **Frame position.** A position `0..=1` morphs from the first frame to the last; between two
//!   frames the output is their linear blend, so it is continuous in the position.
//! * **Mip levels.** Each frame is stored once per octave of bandwidth: level `m` keeps the first
//!   [`LEVEL_HARMONICS`]`[m]` harmonics (1023, 512, 256, ... 1), made by an inverse FFT of the
//!   truncated spectrum (a textbook "FFT truncation"), at a length of sixteen samples per top
//!   harmonic (at most 2048). [`level_for`] picks the richest level whose top harmonic stays below
//!   Nyquist for a fundamental, so a read never aliases; [`Wavetable::read`] interpolates the
//!   cycle with a four-point Hermite and the two frames linearly.
//! * **Peak level.** Each frame is scaled so its full-bandwidth waveform peaks at 1. A waveform
//!   with a jump rings at the top (Gibbs: a jump of 2 overshoots by 18 %), so a square or a saw
//!   sits a little under 1 between its jumps.
//!
//! The bank is built once, on first use, off the audio thread ([`factory_bank`]); reading is
//! allocation-free and lock-free. [`display_frame`] draws one interpolated frame for a panel
//! without building the bank.

pub mod edit;

use std::sync::OnceLock;

use crate::Rng;
use crate::det_math::exp2_det_f64;
use crate::det_trig::{cos_cycles, sin_cycles};
use crate::sample_read::hermite4;

/// Number of frames in every factory table (and in an imported one unless it asks for more).
pub const FRAMES: usize = 16;
/// Most frames an imported or edited table can have.
pub const MAX_FRAMES: usize = 64;
/// The frame counts an imported or edited table can be built with.
pub const FRAME_COUNTS: [usize; 3] = [FRAMES, 32, MAX_FRAMES];
/// Number of factory tables.
pub const TABLE_COUNT: usize = 12;
/// The device's table choices: the factory tables, then the imported one (index
/// [`IMPORTED_TABLE`]).
pub const TABLE_CHOICES: [&str; TABLE_COUNT + 1] = {
    let mut names = [""; TABLE_COUNT + 1];
    let mut i = 0;
    while i < TABLE_COUNT {
        names[i] = TABLE_NAMES[i];
        i += 1;
    }
    names[TABLE_COUNT] = "imported";
    names
};
/// Index of the imported table in [`TABLE_CHOICES`] (one past the last factory table).
pub const IMPORTED_TABLE: usize = TABLE_COUNT;
/// Highest harmonic a frame defines (a 2048-sample cycle has room for 1023).
pub const MAX_HARMONICS: usize = 1023;
/// Number of mip levels.
pub const LEVELS: usize = 11;
/// Highest harmonic kept by each mip level: level 0 is full bandwidth, each next level halves it.
pub const LEVEL_HARMONICS: [usize; LEVELS] = [1023, 512, 256, 128, 64, 32, 16, 8, 4, 2, 1];
/// Samples per cycle of each mip level (sixteen per top harmonic, at most 2048): powers of two.
pub const LEVEL_LEN: [usize; LEVELS] = [2048, 2048, 2048, 2048, 1024, 512, 256, 128, 64, 32, 16];
/// Longest stored cycle.
pub const CYCLE_LEN: usize = 2048;
/// The factory table names, in table order.
pub const TABLE_NAMES: [&str; TABLE_COUNT] = [
    "saw>square",
    "pulse width",
    "sine>saw",
    "sine>hollow",
    "triangle>saw",
    "vowels",
    "harmonic sweep",
    "sync sweep",
    "fm 1:2",
    "fm 1:3",
    "digital",
    "organ",
];

/// Floats of one frame over all its mip levels.
const FRAME_FLOATS: usize = 10224;
/// Where each level starts inside a frame's floats.
const LEVEL_OFFSET: [usize; LEVELS] = [
    0, 2048, 4096, 6144, 8192, 9216, 9728, 9984, 10112, 10176, 10208,
];
/// Floats of a whole table of [`FRAMES`] frames over all their mip levels (see
/// [`build_pyramid`]).
pub const PYRAMID_LEN: usize = FRAMES * FRAME_FLOATS;

/// Floats of a table of `frames` frames over all their mip levels (see
/// [`build_pyramid_frames`]).
pub const fn pyramid_len(frames: usize) -> usize {
    frames * FRAME_FLOATS
}

/// The number of frames of a table stored as `len` floats: `None` unless `len` is a whole
/// number of frames, from two to [`MAX_FRAMES`].
#[inline]
pub fn frames_of(len: usize) -> Option<usize> {
    let frames = len / FRAME_FLOATS;
    (len == frames * FRAME_FLOATS && (2..=MAX_FRAMES).contains(&frames)).then_some(frames)
}
/// Size of the time-domain drawing of the hard-sync sweep (four times the cycle, to keep the
/// jumps from folding into the harmonics we keep).
const SYNC_DRAW_LEN: usize = 4096;
/// Seed of the "digital" table's random spectra.
const DIGITAL_SEED: u64 = 0x5741_5645_5441_424C;

/// The mip level to read at `freq_hz` and `sample_rate`: the richest whose top harmonic is still
/// below Nyquist (level 0 for fundamentals under about 23 Hz, the sine level above Nyquist).
#[inline]
pub fn level_for(freq_hz: f32, sample_rate: f32) -> usize {
    let room = 0.5 * sample_rate / freq_hz.max(1.0e-3);
    // Harmonics that fit below Nyquist; saturate before the cast.
    let room = if room >= 1_024.0 {
        1_024
    } else {
        room as usize
    };
    LEVEL_HARMONICS
        .iter()
        .position(|&h| h <= room)
        .unwrap_or(LEVELS - 1)
}

/// One table: [`FRAMES`] frames of [`LEVELS`] mip levels, all in one allocation.
#[derive(Debug, Clone, PartialEq)]
pub struct Wavetable {
    data: Box<[f32]>,
}

impl Wavetable {
    /// The cycle of `frame` at mip `level` (length [`LEVEL_LEN`]`[level]`).
    pub fn cycle(&self, frame: usize, level: usize) -> &[f32] {
        let at = frame.min(FRAMES - 1) * FRAME_FLOATS + LEVEL_OFFSET[level.min(LEVELS - 1)];
        &self.data[at..at + LEVEL_LEN[level.min(LEVELS - 1)]]
    }

    /// Every frame over all its mip levels, as [`read_pyramid`] reads them.
    pub fn pyramid(&self) -> &[f32] {
        &self.data
    }

    /// Reads the table at frame `position` (`0..=1`, clamped) and `phase` (cycles, any value:
    /// only the fractional part counts) from mip `level`. Allocation-free.
    #[inline]
    pub fn read(&self, level: usize, position: f32, phase: f64) -> f32 {
        read_pyramid(&self.data, level, position, phase)
    }
}

/// Reads a table stored as a whole number of frames (a [`Wavetable::pyramid`], or one made by
/// [`build_pyramid`] or [`build_pyramid_frames`]; see [`frames_of`]) at frame `position`
/// (`0..=1`, clamped) and `phase` (cycles) from mip `level`. Allocation-free; any other length
/// reads as silence.
#[inline]
pub fn read_pyramid(data: &[f32], level: usize, position: f32, phase: f64) -> f32 {
    let Some(frames) = frames_of(data.len()) else {
        return 0.0;
    };
    let level = level.min(LEVELS - 1);
    let len = LEVEL_LEN[level];
    let x = (phase - phase.floor()) * len as f64;
    let i = (x as usize).min(len - 1);
    let frac = (x - i as f64) as f32;
    let at = position.clamp(0.0, 1.0) * (frames - 1) as f32;
    let a = (at as usize).min(frames - 2);
    let blend = at - a as f32;
    let first = read_frame(data, level, a, i, frac);
    if blend == 0.0 {
        return first;
    }
    let second = read_frame(data, level, a + 1, i, frac);
    first + (second - first) * blend
}

#[inline]
fn read_frame(data: &[f32], level: usize, frame: usize, i: usize, frac: f32) -> f32 {
    let len = LEVEL_LEN[level];
    let mask = len - 1;
    let base = frame * FRAME_FLOATS + LEVEL_OFFSET[level];
    let cycle = &data[base..base + len];
    hermite4(
        cycle[(i + len - 1) & mask],
        cycle[i],
        cycle[(i + 1) & mask],
        cycle[(i + 2) & mask],
        frac,
    )
}

/// Builds a table from audio: `source` is mono samples cut into frames of [`CYCLE_LEN`]
/// samples (a remainder shorter than a frame is dropped). A source with a single frame or less
/// is one cycle of any length, resampled to the frame length. A source of more than [`FRAMES`]
/// frames contributes [`FRAMES`] evenly spaced ones; fewer frames repeat the nearest one.
/// Each frame is analysed, scaled so its full-bandwidth waveform peaks at 1 (a silent frame
/// stays silent) and stored over every mip level like the factory tables, so the result plays
/// without aliasing. Non-finite samples read as 0. `None` for fewer than two samples.
///
/// The result is [`PYRAMID_LEN`] floats for [`read_pyramid`]. It runs a few hundred FFTs: call
/// it off the audio thread.
pub fn build_pyramid(source: &[f32]) -> Option<Vec<f32>> {
    build_pyramid_frames(source, FRAMES)
}

/// [`build_pyramid`] for a table of `frames` frames (one of [`FRAME_COUNTS`], or any count from
/// two to [`MAX_FRAMES`]; a count out of range is clamped into it): a source of more than that
/// many frames contributes that many evenly spaced ones, fewer frames repeat the nearest one.
/// The result is [`pyramid_len`]`(frames)` floats. With [`FRAMES`] it is [`build_pyramid`].
pub fn build_pyramid_frames(source: &[f32], frames: usize) -> Option<Vec<f32>> {
    if source.len() < 2 {
        return None;
    }
    let frames = frames.clamp(2, MAX_FRAMES);
    let clean = |x: f32| if x.is_finite() { f64::from(x) } else { 0.0 };
    let whole = source.len() / CYCLE_LEN;
    let mut synth = Synth::new();
    let mut data = vec![0.0f32; pyramid_len(frames)];
    let mut frame_cache: Vec<(usize, Spectrum, f64)> = Vec::new();
    for frame in 0..frames {
        let pick = if whole <= 1 {
            0
        } else {
            (frame * (whole - 1) + (frames - 1) / 2) / (frames - 1)
        };
        let at = match frame_cache.iter().position(|(p, _, _)| *p == pick) {
            Some(at) => at,
            None => {
                let x: Vec<f64> = if whole == 0 {
                    // One short cycle, stretched over the frame (linear, wrapping).
                    let n = source.len();
                    (0..CYCLE_LEN)
                        .map(|k| {
                            let pos = k as f64 * n as f64 / CYCLE_LEN as f64;
                            let i = (pos as usize).min(n - 1);
                            let f = pos - i as f64;
                            let (a, b) = (clean(source[i]), clean(source[(i + 1) % n]));
                            a + (b - a) * f
                        })
                        .collect()
                } else {
                    source[pick * CYCLE_LEN..(pick + 1) * CYCLE_LEN]
                        .iter()
                        .map(|&v| clean(v))
                        .collect()
                };
                let spec = from_time(&x);
                let gain = synth.peak_gain(&spec);
                frame_cache.push((pick, spec, gain));
                frame_cache.len() - 1
            }
        };
        let (_, spec, gain) = &frame_cache[at];
        for level in 0..LEVELS {
            let base = frame * FRAME_FLOATS + LEVEL_OFFSET[level];
            let out = &mut data[base..base + LEVEL_LEN[level]];
            synth.render(spec, LEVEL_HARMONICS[level], *gain, out);
        }
    }
    Some(data)
}

/// The factory tables.
#[derive(Debug)]
pub struct WavetableBank {
    tables: Vec<Wavetable>,
}

impl WavetableBank {
    /// Builds every table. Takes a moment (a few hundred inverse FFTs): call it off the audio
    /// thread, or use [`factory_bank`], which does it once.
    pub fn build() -> Self {
        let mut synth = Synth::new();
        Self {
            tables: (0..TABLE_COUNT).map(|t| synth.table(t)).collect(),
        }
    }

    /// Table `index` (clamped to the last table).
    pub fn table(&self, index: usize) -> &Wavetable {
        &self.tables[index.min(TABLE_COUNT - 1)]
    }

    /// Number of tables ([`TABLE_COUNT`]).
    pub fn len(&self) -> usize {
        self.tables.len()
    }

    /// Whether the bank holds no table (never, for the factory bank).
    pub fn is_empty(&self) -> bool {
        self.tables.is_empty()
    }
}

/// The factory bank, built on first use and shared by every device and thread.
pub fn factory_bank() -> &'static WavetableBank {
    static BANK: OnceLock<WavetableBank> = OnceLock::new();
    BANK.get_or_init(WavetableBank::build)
}

/// Writes one cycle of table `table` at frame `position` (`0..=1`) into `out` (full bandwidth,
/// resampled linearly to `out.len()` points, the first point at phase 0), for a panel display.
/// Does not build the bank.
pub fn display_frame(table: usize, position: f32, out: &mut [f32]) {
    if out.is_empty() {
        return;
    }
    let at = position.clamp(0.0, 1.0) * (FRAMES - 1) as f32;
    let a = (at as usize).min(FRAMES - 2);
    let blend = at - a as f32;
    let mut synth = Synth::new();
    let first = synth.cycle(table, a);
    let second = if blend == 0.0 {
        first.clone()
    } else {
        synth.cycle(table, a + 1)
    };
    let points = out.len();
    for (n, o) in out.iter_mut().enumerate() {
        let x = n as f64 / points as f64 * CYCLE_LEN as f64;
        let i = (x as usize).min(CYCLE_LEN - 1);
        let f = (x - i as f64) as f32;
        let read = |c: &[f32]| c[i] + (c[(i + 1) % CYCLE_LEN] - c[i]) * f;
        let (u, v) = (read(&first), read(&second));
        *o = u + (v - u) * blend;
    }
}

// ------------------------------------------------------------------------------------- spectra

/// One harmonic: `re` is the amplitude of its sine, `im` the amplitude of its cosine.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Harmonic {
    re: f64,
    im: f64,
}

/// A frame: harmonics `1..=MAX_HARMONICS` (index 0, the DC, stays zero).
type Spectrum = Vec<Harmonic>;

fn silent() -> Spectrum {
    vec![Harmonic::default(); MAX_HARMONICS + 1]
}

/// A spectrum whose harmonic `h` is a sine of amplitude `amp(h)`.
fn sines(amp: impl Fn(usize) -> f64) -> Spectrum {
    let mut s = silent();
    for (h, x) in s.iter_mut().enumerate().skip(1) {
        x.re = amp(h);
    }
    s
}

fn odd(h: usize) -> bool {
    h % 2 == 1
}

/// `exp(-x^2)` from the deterministic `2^x`.
fn gauss(x: f64) -> f64 {
    exp2_det_f64(-x * x * std::f64::consts::LOG2_E)
}

/// The five vowels' first three formants in Hz (public textbook averages for a male voice).
const VOWELS: [[f64; 3]; 5] = [
    [800.0, 1150.0, 2900.0],
    [400.0, 1600.0, 2700.0],
    [270.0, 2140.0, 2950.0],
    [450.0, 800.0, 2830.0],
    [325.0, 700.0, 2530.0],
];

/// Spectrum of `table` at frame `frame` before the level scaling.
fn raw_spectrum(table: usize, frame: usize) -> Spectrum {
    use std::f64::consts::PI;
    let t = frame.min(FRAMES - 1) as f64 / (FRAMES - 1) as f64;
    let pi_h = |h: usize| PI * h as f64;
    match table {
        // A falling saw whose even harmonics fade out: a square at the end.
        0 => sines(|h| {
            let even = if odd(h) { 2.0 * t } else { 0.0 };
            2.0 / pi_h(h) * ((1.0 - t) + even)
        }),
        // A pulse narrowing from 50 % to 5 %.
        1 => {
            let d = 0.5 - 0.45 * t;
            let mut s = silent();
            for (h, x) in s.iter_mut().enumerate().skip(1) {
                let turn = h as f64 * d;
                x.re = 2.0 * (1.0 - cos_cycles(turn)) / pi_h(h);
                x.im = 2.0 * sin_cycles(turn) / pi_h(h);
            }
            s
        }
        // A sine that gains harmonics one by one, the newest fading in: a saw at the end.
        2 => {
            let count = 1.0 + 62.0 * t;
            sines(|h| 2.0 / pi_h(h) * (count - h as f64 + 1.0).clamp(0.0, 1.0))
        }
        // The same with odd harmonics only: ends on a square.
        3 => {
            let count = 1.0 + 62.0 * t;
            sines(|h| {
                if odd(h) {
                    4.0 / pi_h(h) * (count - h as f64 + 1.0).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            })
        }
        // A triangle blended into a falling saw.
        4 => sines(|h| {
            let tri = if odd(h) {
                let sign = if (h / 2) % 2 == 0 { 1.0 } else { -1.0 };
                8.0 / (PI * PI) * sign / (h * h) as f64
            } else {
                0.0
            };
            (1.0 - t) * tri + t * 2.0 / pi_h(h)
        }),
        // a, e, i, o, u: three formant peaks over a falling source, sliding between vowels.
        5 => {
            let v = t * (VOWELS.len() - 1) as f64;
            let i = (v as usize).min(VOWELS.len() - 2);
            let f = v - i as f64;
            let formant = |k: usize| VOWELS[i][k] + (VOWELS[i + 1][k] - VOWELS[i][k]) * f;
            let (gain, width) = ([1.0, 0.7, 0.4], [110.0, 160.0, 260.0]);
            // The table is written for a 110 Hz cycle: harmonic `h` sits at 110 h Hz.
            sines(|h| {
                let hz = 110.0 * h as f64;
                let peaks: f64 = (0..3)
                    .map(|k| gain[k] * gauss((hz - formant(k)) / width[k]))
                    .sum();
                (0.03 + peaks) / h as f64
            })
        }
        // A resonant peak climbing from the fundamental to the 32nd harmonic.
        6 => {
            let centre = 1.0 + 31.0 * t;
            let width = 1.0 + 0.15 * centre;
            sines(|h| (0.5 + 8.0 * gauss((h as f64 - centre) / width)) / h as f64)
        }
        // A saw synced to a master cycle: the slave runs one to eight times per cycle.
        7 => {
            let ratio = 1.0 + 7.0 * t;
            let x: Vec<f64> = (0..SYNC_DRAW_LEN)
                .map(|n| {
                    let p = ratio * n as f64 / SYNC_DRAW_LEN as f64;
                    1.0 - 2.0 * (p - p.floor())
                })
                .collect();
            from_time(&x)
        }
        // Phase modulation, modulator at twice the carrier, the index opening from 0 to 6.
        8 => phase_modulated(2.0, 6.0 * t),
        // The same with the modulator at three times the carrier, index 0 to 5.
        9 => phase_modulated(3.0, 5.0 * t),
        // Four seeded random spectra with a falling slope, crossfaded.
        10 => {
            let keys = digital_keys();
            let v = t * (keys.len() - 1) as f64;
            let i = (v as usize).min(keys.len() - 2);
            let f = v - i as f64;
            let mut s = silent();
            for (h, x) in s.iter_mut().enumerate() {
                x.re = keys[i][h].re + (keys[i + 1][h].re - keys[i][h].re) * f;
                x.im = keys[i][h].im + (keys[i + 1][h].im - keys[i][h].im) * f;
            }
            s
        }
        // Drawbar partials 1, 2, 3, 4, 5, 6 and 8 whose levels swell in turn.
        _ => {
            const PARTIALS: [(usize, f64); 7] = [
                (1, 1.0),
                (2, 0.8),
                (3, 0.8),
                (4, 0.6),
                (5, 0.4),
                (6, 0.3),
                (8, 0.2),
            ];
            let mut s = silent();
            for (k, (h, level)) in PARTIALS.iter().enumerate() {
                let swell = 0.5 + 0.5 * cos_cycles(1.5 * t - k as f64 / PARTIALS.len() as f64);
                s[*h].re = level * (0.35 + 0.65 * swell);
            }
            s
        }
    }
}

/// `sin(2 pi p + index sin(2 pi ratio p))`, drawn over one cycle and analysed.
fn phase_modulated(ratio: f64, index: f64) -> Spectrum {
    let m = CYCLE_LEN;
    let x: Vec<f64> = (0..m)
        .map(|n| {
            let p = n as f64 / m as f64;
            sin_cycles(p + index / std::f64::consts::TAU * sin_cycles(ratio * p))
        })
        .collect();
    from_time(&x)
}

/// The "digital" table's four keyframes: random amplitude and phase for harmonics 1 to 48.
fn digital_keys() -> [Spectrum; 4] {
    let mut rng = Rng::new(DIGITAL_SEED);
    std::array::from_fn(|_| {
        let mut s = silent();
        for (h, x) in s.iter_mut().enumerate().take(49).skip(1) {
            let amp = f64::from(rng.next_f32());
            let amp = amp * amp / (h as f64).sqrt();
            let turn = f64::from(rng.next_f32());
            x.re = amp * cos_cycles(turn);
            x.im = amp * sin_cycles(turn);
        }
        s
    })
}

/// The harmonics of one cycle drawn in the time domain (`x.len()` a power of two, at least 2048).
fn from_time(x: &[f64]) -> Spectrum {
    let m = x.len();
    let fft = Fft::new(m);
    let mut re = x.to_vec();
    let mut im = vec![0.0; m];
    fft.run(&mut re, &mut im, -1.0);
    // x = sum s sin + c cos gives X[h] = m/2 (c - i s).
    let scale = 2.0 / m as f64;
    let mut s = silent();
    for (h, out) in s.iter_mut().enumerate().take(m / 2).skip(1) {
        out.re = -im[h] * scale;
        out.im = re[h] * scale;
    }
    s
}

// ---------------------------------------------------------------------------------------- FFT

/// A radix-2 complex FFT with twiddles from the deterministic sine.
struct Fft {
    n: usize,
    cos: Vec<f64>,
    sin: Vec<f64>,
}

impl Fft {
    fn new(n: usize) -> Self {
        debug_assert!(n.is_power_of_two() && n >= 2);
        let turn = |k: usize| k as f64 / n as f64;
        Self {
            n,
            cos: (0..n / 2).map(|k| cos_cycles(turn(k))).collect(),
            sin: (0..n / 2).map(|k| sin_cycles(turn(k))).collect(),
        }
    }

    /// In place, unnormalised: `sign` -1 is the forward transform, +1 the inverse.
    fn run(&self, re: &mut [f64], im: &mut [f64], sign: f64) {
        let n = self.n;
        let bits = n.trailing_zeros();
        for i in 0..n {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut half = 1;
        while half < n {
            let step = n / (2 * half);
            for start in (0..n).step_by(2 * half) {
                for k in 0..half {
                    let (wr, wi) = (self.cos[k * step], sign * self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            half *= 2;
        }
    }
}

// --------------------------------------------------------------------------------- the builder

/// Builds frames: holds the inverse FFTs of every cycle length.
struct Synth {
    ffts: Vec<Fft>,
    re: Vec<f64>,
    im: Vec<f64>,
}

impl Synth {
    fn new() -> Self {
        Self {
            ffts: Vec::new(),
            re: Vec::new(),
            im: Vec::new(),
        }
    }

    /// Writes the first `harmonics` harmonics of `spec` as one cycle of `out.len()` samples,
    /// scaled by `gain`.
    fn render(&mut self, spec: &[Harmonic], harmonics: usize, gain: f64, out: &mut [f32]) {
        let n = out.len();
        let at = match self.ffts.iter().position(|f| f.n == n) {
            Some(at) => at,
            None => {
                self.ffts.push(Fft::new(n));
                self.ffts.len() - 1
            }
        };
        self.re.clear();
        self.re.resize(n, 0.0);
        self.im.clear();
        self.im.resize(n, 0.0);
        for (h, x) in spec.iter().enumerate().take(harmonics + 1).skip(1) {
            self.re[h] = x.re;
            self.im[h] = x.im;
        }
        self.ffts[at].run(&mut self.re, &mut self.im, 1.0);
        // sum (re + i im) e^{i w n}: the imaginary part is sum re sin + im cos.
        for (o, v) in out.iter_mut().zip(&self.im) {
            *o = (v * gain) as f32;
        }
    }

    /// The gain that makes the full-bandwidth cycle of `spec` peak at 1.
    fn peak_gain(&mut self, spec: &[Harmonic]) -> f64 {
        let mut full = vec![0.0f32; CYCLE_LEN];
        self.render(spec, MAX_HARMONICS, 1.0, &mut full);
        let peak = full.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > 1.0e-9 {
            1.0 / f64::from(peak)
        } else {
            1.0
        }
    }

    /// One full-bandwidth, peak-normalised cycle.
    fn cycle(&mut self, table: usize, frame: usize) -> Vec<f32> {
        let spec = raw_spectrum(table, frame);
        let gain = self.peak_gain(&spec);
        let mut out = vec![0.0f32; CYCLE_LEN];
        self.render(&spec, MAX_HARMONICS, gain, &mut out);
        out
    }

    fn table(&mut self, table: usize) -> Wavetable {
        let mut data = vec![0.0f32; FRAMES * FRAME_FLOATS];
        for frame in 0..FRAMES {
            let spec = raw_spectrum(table, frame);
            let gain = self.peak_gain(&spec);
            for level in 0..LEVELS {
                let at = frame * FRAME_FLOATS + LEVEL_OFFSET[level];
                let out = &mut data[at..at + LEVEL_LEN[level]];
                self.render(&spec, LEVEL_HARMONICS[level], gain, out);
            }
        }
        Wavetable {
            data: data.into_boxed_slice(),
        }
    }
}

// ------------------------------------------------------------------------- the additive waves

/// Number of waveforms in the additive bank ([`wave_bank`]).
pub const WAVE_COUNT: usize = 32;
/// The additive waveform names, in bank order.
pub const WAVE_NAMES: [&str; WAVE_COUNT] = [
    "sine",
    "saw",
    "square",
    "triangle",
    "pulse 25",
    "pulse 10",
    "octave saw",
    "soft saw",
    "soft square",
    "bright saw",
    "hollow",
    "organ 1",
    "organ 2",
    "organ 3",
    "sine 2nd",
    "sine 3rd",
    "vowel a",
    "vowel e",
    "vowel i",
    "vowel o",
    "vowel u",
    "peak 4",
    "peak 8",
    "peak 16",
    "triple",
    "pairs",
    "bell",
    "random a",
    "random b",
    "random c",
    "random d",
    "buzz",
];
/// Seed of the "random" waves' spectra.
const WAVE_SEED: u64 = 0x5741_5645_424F_4E4B;

/// A spectrum of a few partials `(harmonic, amplitude)`.
fn partials(list: &[(usize, f64)]) -> Spectrum {
    let mut s = silent();
    for (h, a) in list {
        s[*h].re = *a;
    }
    s
}

/// A pulse of duty `d` (a spectrum with sine and cosine terms, as in the pulse-width table).
fn pulse(d: f64) -> Spectrum {
    let mut s = silent();
    for (h, x) in s.iter_mut().enumerate().skip(1) {
        let turn = h as f64 * d;
        let pi_h = std::f64::consts::PI * h as f64;
        x.re = 2.0 * (1.0 - cos_cycles(turn)) / pi_h;
        x.im = 2.0 * sin_cycles(turn) / pi_h;
    }
    s
}

/// Spectrum of vowel `v` (0..5) written for a 110 Hz cycle, like the vowel table.
fn vowel(v: usize) -> Spectrum {
    let (gain, width) = ([1.0, 0.7, 0.4], [110.0, 160.0, 260.0]);
    sines(|h| {
        let hz = 110.0 * h as f64;
        let peaks: f64 = (0..3)
            .map(|k| gain[k] * gauss((hz - VOWELS[v][k]) / width[k]))
            .sum();
        (0.03 + peaks) / h as f64
    })
}

/// A resonant peak at harmonic `centre` over a falling slope.
fn peak(centre: f64) -> Spectrum {
    let width = 1.0 + 0.15 * centre;
    sines(|h| (0.4 + 6.0 * gauss((h as f64 - centre) / width)) / h as f64)
}

/// A seeded random spectrum over the first 24 harmonics.
fn random_wave(index: usize) -> Spectrum {
    let mut rng = Rng::new(WAVE_SEED ^ (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut s = silent();
    for (h, x) in s.iter_mut().enumerate().take(25).skip(1) {
        let amp = f64::from(rng.next_f32());
        let amp = amp * amp / (h as f64).sqrt();
        let turn = f64::from(rng.next_f32());
        x.re = amp * cos_cycles(turn);
        x.im = amp * sin_cycles(turn);
    }
    s
}

/// Spectrum of additive wave `index` before the level scaling.
fn wave_spectrum(index: usize) -> Spectrum {
    use std::f64::consts::PI;
    match index {
        0 => partials(&[(1, 1.0)]),
        1 => sines(|h| 1.0 / h as f64),
        2 => sines(|h| if odd(h) { 1.0 / h as f64 } else { 0.0 }),
        3 => sines(|h| {
            if odd(h) {
                let sign = if (h / 2) % 2 == 0 { 1.0 } else { -1.0 };
                8.0 / (PI * PI) * sign / (h * h) as f64
            } else {
                0.0
            }
        }),
        4 => pulse(0.25),
        5 => pulse(0.1),
        6 => sines(|h| if odd(h) { 0.0 } else { 1.0 / h as f64 }),
        7 => sines(|h| 1.0 / (h * h) as f64),
        8 => sines(|h| if odd(h) { 1.0 / (h * h) as f64 } else { 0.0 }),
        9 => sines(|h| 1.0 / (h as f64).sqrt()),
        10 => sines(|h| if odd(h) && h > 1 { 1.0 / h as f64 } else { 0.0 }),
        11 => partials(&[(1, 1.0), (2, 0.8), (3, 0.6), (4, 0.4)]),
        12 => partials(&[(1, 1.0), (3, 0.7), (5, 0.5)]),
        13 => partials(&[(1, 1.0), (2, 0.8), (4, 0.6), (8, 0.5)]),
        14 => partials(&[(1, 1.0), (2, 0.5)]),
        15 => partials(&[(1, 1.0), (3, 0.5)]),
        16..=20 => vowel(index - 16),
        21 => peak(4.0),
        22 => peak(8.0),
        23 => peak(16.0),
        24 => sines(|h| if h % 3 == 0 { 1.0 / h as f64 } else { 0.0 }),
        25 => sines(|h| if (h - 1) % 4 < 2 { 1.0 / h as f64 } else { 0.0 }),
        26 => partials(&[(1, 1.0), (2, 0.7), (4, 0.6), (5, 0.4), (7, 0.3)]),
        27..=30 => random_wave(index),
        _ => sines(|h| if h <= 24 { 1.0 } else { 0.0 }),
    }
}

/// The additive bank: [`WAVE_COUNT`] single cycles, each at every mip level (the layout of one
/// frame of a [`Wavetable`]).
#[derive(Debug)]
pub struct WaveBank {
    data: Box<[f32]>,
}

impl WaveBank {
    /// Builds every wave (a few hundred microseconds each): call it off the audio thread, or
    /// use [`wave_bank`], which does it once.
    pub fn build() -> Self {
        let mut synth = Synth::new();
        let mut data = vec![0.0f32; WAVE_COUNT * FRAME_FLOATS];
        for wave in 0..WAVE_COUNT {
            let spec = wave_spectrum(wave);
            let gain = synth.peak_gain(&spec);
            for level in 0..LEVELS {
                let at = wave * FRAME_FLOATS + LEVEL_OFFSET[level];
                synth.render(
                    &spec,
                    LEVEL_HARMONICS[level],
                    gain,
                    &mut data[at..at + LEVEL_LEN[level]],
                );
            }
        }
        Self {
            data: data.into_boxed_slice(),
        }
    }

    /// The cycle of wave `index` (clamped) at mip `level` (clamped).
    pub fn cycle(&self, index: usize, level: usize) -> &[f32] {
        let level = level.min(LEVELS - 1);
        let at = index.min(WAVE_COUNT - 1) * FRAME_FLOATS + LEVEL_OFFSET[level];
        &self.data[at..at + LEVEL_LEN[level]]
    }

    /// Reads wave `index` at `phase` (cycles, only the fractional part counts) from mip
    /// `level` with a four-point Hermite. Allocation-free.
    #[inline]
    pub fn read(&self, index: usize, level: usize, phase: f64) -> f32 {
        let level = level.min(LEVELS - 1);
        let len = LEVEL_LEN[level];
        let x = (phase - phase.floor()) * len as f64;
        let i = (x as usize).min(len - 1);
        let frac = (x - i as f64) as f32;
        let base = index.min(WAVE_COUNT - 1) * FRAME_FLOATS + LEVEL_OFFSET[level];
        let cycle = &self.data[base..base + len];
        let mask = len - 1;
        hermite4(
            cycle[(i + len - 1) & mask],
            cycle[i],
            cycle[(i + 1) & mask],
            cycle[(i + 2) & mask],
            frac,
        )
    }
}

/// The additive bank, built on first use and shared by every device and thread.
pub fn wave_bank() -> &'static WaveBank {
    static BANK: OnceLock<WaveBank> = OnceLock::new();
    BANK.get_or_init(WaveBank::build)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bank shared by the tests of this module (built once).
    fn bank() -> &'static WavetableBank {
        factory_bank()
    }

    #[test]
    fn layout_constants_agree() {
        let mut at = 0;
        for l in 0..LEVELS {
            assert_eq!(LEVEL_OFFSET[l], at);
            assert!(LEVEL_LEN[l].is_power_of_two());
            // Sixteen samples per top harmonic, capped at the cycle length.
            assert_eq!(
                LEVEL_LEN[l],
                (16 * LEVEL_HARMONICS[l]).next_power_of_two().min(CYCLE_LEN)
            );
            at += LEVEL_LEN[l];
        }
        assert_eq!(at, FRAME_FLOATS);
        assert_eq!(TABLE_NAMES.len(), TABLE_COUNT);
    }

    #[test]
    fn fft_round_trips_a_known_cycle() {
        let n = 256;
        let x: Vec<f64> = (0..n)
            .map(|i| {
                0.5 * sin_cycles(3.0 * i as f64 / n as f64)
                    + 0.25 * cos_cycles(7.0 * i as f64 / n as f64)
            })
            .collect();
        let s = from_time(&x[..]);
        // Sizes below the cycle length still analyse (only the first harmonics are filled).
        assert!(
            (s[3].re - 0.5).abs() < 1e-9 && s[3].im.abs() < 1e-9,
            "{:?}",
            s[3]
        );
        assert!(
            (s[7].im - 0.25).abs() < 1e-9 && s[7].re.abs() < 1e-9,
            "{:?}",
            s[7]
        );
        assert!(s[4].re.abs() < 1e-9 && s[4].im.abs() < 1e-9);
    }

    #[test]
    fn saw_frame_is_a_falling_saw_peaking_at_one() {
        let b = bank();
        let c = b.table(0).cycle(0, 0);
        let peak = c.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 1.0).abs() < 1e-3, "{peak}");
        // A falling saw: positive just after the start, negative just before the end.
        assert!(c[40] > 0.5 && c[CYCLE_LEN - 40] < -0.5);
        // Zero mean (no DC).
        let mean: f32 = c.iter().sum::<f32>() / CYCLE_LEN as f32;
        assert!(mean.abs() < 1e-4, "{mean}");
    }

    #[test]
    fn last_frame_of_the_first_table_is_a_square() {
        let c = bank().table(0).cycle(FRAMES - 1, 0);
        // The plateau sits under the Gibbs overshoot the peak scaling took out (a jump of 2 rings to 1.18: about 0.85).
        let plateau = |from: usize| c[from..from + 200].iter().sum::<f32>() / 200.0;
        assert!(plateau(200) > 0.83 && plateau(CYCLE_LEN - 400) < -0.83);
        // Odd symmetry: x(t + 1/2) = -x(t).
        for n in [10, 300, 900] {
            assert!((c[n] + c[n + CYCLE_LEN / 2]).abs() < 1e-3);
        }
    }

    #[test]
    fn every_frame_is_finite_and_audible() {
        let b = bank();
        for t in 0..TABLE_COUNT {
            for f in 0..FRAMES {
                for (l, len) in LEVEL_LEN.iter().enumerate() {
                    let c = b.table(t).cycle(f, l);
                    assert_eq!(c.len(), *len);
                    assert!(
                        c.iter().all(|s| s.is_finite() && s.abs() < 2.0),
                        "{t} {f} {l}"
                    );
                    let rms = (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt();
                    // The thin top levels of a sync sweep can be nearly silent: audible down to
                    // level 4 (64 harmonics).
                    if l <= 4 {
                        assert!(rms > 0.05, "table {t} frame {f} level {l}: rms {rms}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_sine_level_is_a_sine() {
        let c = bank().table(0).cycle(0, LEVELS - 1);
        for (n, s) in c.iter().enumerate() {
            let want = sin_cycles(n as f64 / c.len() as f64) as f32;
            // Peak normalisation scales a lone fundamental; compare the shape.
            let peak = c.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((s / peak - want).abs() < 1e-4);
        }
    }

    #[test]
    fn level_for_keeps_the_top_harmonic_below_nyquist() {
        for sr in [44_100.0f32, 48_000.0, 88_200.0, 96_000.0, 192_000.0] {
            for f in [
                10.0f32, 23.0, 55.0, 110.0, 440.0, 1_000.0, 4_186.0, 12_000.0, 30_000.0,
            ] {
                let l = level_for(f, sr);
                let top = LEVEL_HARMONICS[l] as f32 * f;
                assert!(
                    top <= 0.5 * sr || l == LEVELS - 1,
                    "{f} Hz at {sr}: level {l} reaches {top} Hz"
                );
                // And it is the richest such level.
                if l > 0 {
                    assert!(
                        LEVEL_HARMONICS[l - 1] as f32 * f > 0.5 * sr,
                        "{f} Hz at {sr}"
                    );
                }
            }
        }
        assert_eq!(level_for(5.0, 48_000.0), 0);
        assert_eq!(level_for(40_000.0, 48_000.0), LEVELS - 1);
        assert_eq!(level_for(0.0, 48_000.0), 0);
    }

    #[test]
    fn read_matches_the_stored_cycle_at_its_samples() {
        let t = bank().table(2);
        let c = t.cycle(5, 3);
        for n in [0, 1, 77, 1023] {
            let got = t.read(3, 5.0 / (FRAMES - 1) as f32, n as f64 / c.len() as f64);
            assert!((got - c[n]).abs() < 1e-5, "{n}: {got} vs {}", c[n]);
        }
    }

    #[test]
    fn read_is_periodic_and_blends_frames_linearly() {
        let t = bank().table(1);
        let p = 0.3f64;
        assert!((t.read(2, 0.4, p) - t.read(2, 0.4, p + 3.0)).abs() < 1e-6);
        assert!((t.read(2, 0.4, p) - t.read(2, 0.4, p - 1.0)).abs() < 1e-6);
        // Halfway between frames 4 and 5 is their mean.
        let mid = 4.5 / (FRAMES - 1) as f32;
        let (a, b) = (4.0 / (FRAMES - 1) as f32, 5.0 / (FRAMES - 1) as f32);
        let want = 0.5 * (t.read(2, a, p) + t.read(2, b, p));
        assert!((t.read(2, mid, p) - want).abs() < 1e-5);
        // Out-of-range positions clamp to the first and last frame.
        assert_eq!(t.read(2, -3.0, p).to_bits(), t.read(2, 0.0, p).to_bits());
        assert_eq!(t.read(2, 9.0, p).to_bits(), t.read(2, 1.0, p).to_bits());
    }

    #[test]
    fn position_morph_is_continuous() {
        let b = bank();
        for t in 0..TABLE_COUNT {
            let table = b.table(t);
            // Between two frames the sweep is a straight line, so a step of the position moves
            // the output by at most the largest frame-to-frame difference per step.
            for phase in [0.05f64, 0.31, 0.77] {
                let at = |f: usize| table.read(2, f as f32 / (FRAMES - 1) as f32, phase);
                let gap = (1..FRAMES)
                    .map(|f| (at(f) - at(f - 1)).abs())
                    .fold(0.0f32, f32::max);
                let steps = 150 * (FRAMES - 1);
                let allowed = gap * (FRAMES - 1) as f32 / steps as f32 * 1.01 + 1.0e-6;
                let mut prev = table.read(2, 0.0, phase);
                for i in 1..=steps {
                    let now = table.read(2, i as f32 / steps as f32, phase);
                    assert!(
                        (now - prev).abs() <= allowed,
                        "table {t} phase {phase}: step {} > {allowed}",
                        (now - prev).abs()
                    );
                    prev = now;
                }
            }
        }
    }

    #[test]
    fn display_frame_matches_the_bank_cycle() {
        let mut out = [0.0f32; 128];
        display_frame(5, 6.0 / (FRAMES - 1) as f32, &mut out);
        let c = bank().table(5).cycle(6, 0);
        for (n, v) in out.iter().enumerate() {
            let want = c[n * CYCLE_LEN / 128];
            assert!((v - want).abs() < 1e-5, "{n}");
        }
        display_frame(0, 0.0, &mut []);
    }

    #[test]
    fn the_bank_is_deterministic() {
        let again = WavetableBank::build();
        let b = bank();
        for t in 0..TABLE_COUNT {
            assert_eq!(b.table(t), again.table(t), "table {t}");
        }
    }

    #[test]
    fn the_tables_differ_from_each_other() {
        let b = bank();
        for t in 1..TABLE_COUNT {
            assert_ne!(b.table(t - 1).cycle(8, 0), b.table(t).cycle(8, 0));
        }
        // And a table's frames differ along its position.
        for t in 0..TABLE_COUNT {
            assert_ne!(
                b.table(t).cycle(0, 0),
                b.table(t).cycle(FRAMES - 1, 0),
                "table {t}"
            );
        }
    }

    #[test]
    fn the_additive_bank_has_32_distinct_peak_normalised_waves() {
        assert_eq!(WAVE_NAMES.len(), WAVE_COUNT);
        let b = wave_bank();
        for (w, name) in WAVE_NAMES.iter().enumerate() {
            let peak = b.cycle(w, 0).iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!((peak - 1.0).abs() < 1e-3, "{}: peak {peak}", name);
            let mean = b.cycle(w, 0).iter().sum::<f32>() / CYCLE_LEN as f32;
            assert!(mean.abs() < 1e-4, "{}: dc {mean}", name);
            for v in 0..w {
                assert_ne!(b.cycle(v, 0), b.cycle(w, 0), "{v} == {w}");
            }
        }
    }

    #[test]
    fn the_additive_bank_is_deterministic_and_band_limits_by_level() {
        let again = WaveBank::build();
        let b = wave_bank();
        for w in 0..WAVE_COUNT {
            for l in 0..LEVELS {
                assert_eq!(b.cycle(w, l), again.cycle(w, l), "wave {w} level {l}");
            }
        }
        // The top level is a sine at the fundamental for every wave: its read is a pure tone.
        for w in 1..WAVE_COUNT {
            let top = b.cycle(w, LEVELS - 1);
            let n = top.len();
            let fund: f64 = (0..n)
                .map(|i| f64::from(top[i]) * sin_cycles(i as f64 / n as f64))
                .sum::<f64>()
                * 2.0
                / n as f64;
            let fund_c: f64 = (0..n)
                .map(|i| f64::from(top[i]) * cos_cycles(i as f64 / n as f64))
                .sum::<f64>()
                * 2.0
                / n as f64;
            let rest: f64 = (0..n)
                .map(|i| {
                    let p = i as f64 / n as f64;
                    let r = f64::from(top[i]) - fund * sin_cycles(p) - fund_c * cos_cycles(p);
                    r * r
                })
                .sum::<f64>();
            assert!(rest < 1e-8, "wave {w}: {rest}");
        }
    }

    #[test]
    fn the_additive_saw_and_square_have_the_expected_shape() {
        let b = wave_bank();
        // Wave 1 is a rising... falling saw (sine series 1/h): value falls through zero at
        // phase 0.5 and is positive just after 0.
        assert!(b.read(1, 0, 0.02) > 0.5 && b.read(1, 0, 0.98) < -0.5);
        assert!(b.read(2, 0, 0.25) > 0.8 && b.read(2, 0, 0.75) < -0.8);
        assert!(b.read(0, 0, 0.25) > 0.99);
        // Reads wrap and clamp.
        assert_eq!(b.read(2, 0, 1.25), b.read(2, 0, 0.25));
        assert_eq!(b.read(99, 0, 0.3), b.read(WAVE_COUNT - 1, 0, 0.3));
    }

    fn sine_frames(frames: usize) -> Vec<f32> {
        (0..frames * CYCLE_LEN)
            .map(|n| {
                let f = n / CYCLE_LEN;
                let p = (n % CYCLE_LEN) as f64 / CYCLE_LEN as f64;
                // Frame f is a sine with f + 1 cycles, at a different level per frame.
                (0.3 * (f as f64 + 1.0) / frames as f64 * sin_cycles(p * (f as f64 + 1.0))) as f32
            })
            .collect()
    }

    #[test]
    fn the_choices_are_the_factory_tables_then_the_imported_one() {
        assert_eq!(&TABLE_CHOICES[..TABLE_COUNT], &TABLE_NAMES[..]);
        assert_eq!(TABLE_CHOICES[IMPORTED_TABLE], "imported");
        assert_eq!(IMPORTED_TABLE, TABLE_COUNT);
    }

    #[test]
    fn a_factory_table_reads_the_same_through_its_pyramid() {
        let t = bank().table(3);
        assert_eq!(t.pyramid().len(), PYRAMID_LEN);
        for (level, position, phase) in [(0, 0.0, 0.1), (2, 0.4, 0.77), (5, 1.0, 0.5)] {
            assert_eq!(
                t.read(level, position, phase),
                read_pyramid(t.pyramid(), level, position, phase)
            );
        }
        // A buffer of the wrong size reads as silence.
        assert_eq!(read_pyramid(&[0.5; 10], 0, 0.0, 0.3), 0.0);
    }

    #[test]
    fn an_imported_single_cycle_plays_as_that_cycle_normalised() {
        let src: Vec<f32> = (0..CYCLE_LEN)
            .map(|n| 0.25 * sin_cycles(3.0 * n as f64 / CYCLE_LEN as f64) as f32)
            .collect();
        let table = build_pyramid(&src).unwrap();
        assert_eq!(table.len(), PYRAMID_LEN);
        // The full-bandwidth frame is the cycle scaled to peak 1: a sine of three cycles.
        for position in [0.0, 0.5, 1.0] {
            for k in 0..64 {
                let p = f64::from(k) / 64.0;
                let want = sin_cycles(3.0 * p) as f32;
                let got = read_pyramid(&table, 0, position, p);
                assert!((got - want).abs() < 0.01, "{position} {p}: {got} {want}");
            }
        }
    }

    #[test]
    fn an_imported_table_with_many_frames_morphs_through_evenly_spaced_frames() {
        let table = build_pyramid(&sine_frames(64)).unwrap();
        // Frame 0 is one cycle, the last is 64 cycles; the middle frames lie in between.
        let count = |position: f32| {
            let n = 4096;
            let mut crossings = 0;
            let mut last = read_pyramid(&table, 0, position, 0.0);
            for k in 1..=n {
                let v = read_pyramid(&table, 0, position, f64::from(k) / f64::from(n));
                if (last < 0.0) != (v < 0.0) {
                    crossings += 1;
                }
                last = v;
            }
            crossings
        };
        assert!(count(0.0) <= 3, "{}", count(0.0));
        assert!(count(1.0) >= 120, "{}", count(1.0));
        assert!(count(0.5) > count(0.0) && count(0.5) < count(1.0));
        // A table of two frames repeats the nearest ones: the first eight frames are the first.
        let two = build_pyramid(&sine_frames(2)).unwrap();
        assert_eq!(
            read_pyramid(&two, 0, 0.0, 0.3),
            read_pyramid(&two, 0, 0.4, 0.3)
        );
        assert_ne!(
            read_pyramid(&two, 0, 0.0, 0.3),
            read_pyramid(&two, 0, 1.0, 0.3)
        );
    }

    #[test]
    fn an_imported_table_is_band_limited_at_every_level() {
        // A saw has every harmonic: the top levels keep only their share.
        let saw: Vec<f32> = (0..CYCLE_LEN)
            .map(|n| 2.0 * n as f32 / CYCLE_LEN as f32 - 1.0)
            .collect();
        let table = build_pyramid(&saw).unwrap();
        for level in 0..LEVELS {
            let len = LEVEL_LEN[level];
            let cycle: Vec<f64> = (0..len)
                .map(|i| f64::from(read_pyramid(&table, level, 0.0, i as f64 / len as f64)))
                .collect();
            // Energy above the level's top harmonic.
            let top = LEVEL_HARMONICS[level];
            let mut above = 0.0;
            for h in (top + 1)..(len / 2) {
                let w = h as f64 / len as f64;
                let (mut re, mut im) = (0.0, 0.0);
                for (i, v) in cycle.iter().enumerate() {
                    let p = i as f64 / len as f64;
                    re += v * sin_cycles(w * len as f64 * p);
                    im += v * cos_cycles(w * len as f64 * p);
                }
                above += (re * re + im * im) / (len * len) as f64;
            }
            assert!(above < 1e-3, "level {level}: {above}");
        }
    }

    #[test]
    fn silence_and_garbage_import_without_trouble() {
        assert!(build_pyramid(&[]).is_none());
        assert!(build_pyramid(&[0.3]).is_none());
        let silent = build_pyramid(&vec![0.0; 3 * CYCLE_LEN]).unwrap();
        assert!(silent.iter().all(|&v| v == 0.0));
        let mut bad = sine_frames(4);
        bad[7] = f32::NAN;
        bad[900] = f32::INFINITY;
        let table = build_pyramid(&bad).unwrap();
        assert!(table.iter().all(|v| v.is_finite()));
        // A short fragment stretches into one cycle.
        let short = build_pyramid(&[0.0, 1.0, 0.0, -1.0]).unwrap();
        assert!(short.iter().any(|&v| v.abs() > 0.5));
    }

    #[test]
    fn building_a_pyramid_is_deterministic() {
        let a = build_pyramid(&sine_frames(8)).unwrap();
        let b = build_pyramid(&sine_frames(8)).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn a_table_can_have_more_frames_and_reads_across_all_of_them() {
        assert_eq!(frames_of(PYRAMID_LEN), Some(FRAMES));
        assert_eq!(frames_of(pyramid_len(64)), Some(64));
        assert_eq!(frames_of(pyramid_len(65)), None);
        assert_eq!(
            frames_of(FRAME_FLOATS),
            None,
            "one frame cannot be interpolated"
        );
        assert_eq!(frames_of(PYRAMID_LEN + 1), None);
        // Sixty-four frames of sines: frame f holds harmonic 1 + f / 8.
        let mut source = vec![0.0f32; 64 * CYCLE_LEN];
        for f in 0..64 {
            let h = 1 + f / 8;
            for n in 0..CYCLE_LEN {
                source[f * CYCLE_LEN + n] =
                    (std::f64::consts::TAU * (h * n) as f64 / CYCLE_LEN as f64).sin() as f32;
            }
        }
        let table = build_pyramid_frames(&source, 64).unwrap();
        assert_eq!(table.len(), pyramid_len(64));
        assert_eq!(
            build_pyramid_frames(&source, 16).unwrap(),
            build_pyramid(&source).unwrap()
        );
        // Position 1 reads the last frame (harmonic 8), 0 the first (harmonic 1).
        let read = |t: &[f32], p: f32, ph: f64| read_pyramid(t, 0, p, ph);
        for ph in [0.1, 0.3, 0.77] {
            let first = (std::f64::consts::TAU * ph).sin() as f32;
            let last = (std::f64::consts::TAU * 8.0 * ph).sin() as f32;
            assert!((read(&table, 0.0, ph) - first).abs() < 0.01);
            assert!((read(&table, 1.0, ph) - last).abs() < 0.01);
        }
        // Frame 8 of 64 holds harmonic 2.
        let at8 = 8.0 / 63.0;
        let want = (std::f64::consts::TAU * 2.0 * 0.3).sin() as f32;
        assert!((read(&table, at8, 0.3) - want).abs() < 0.01);
        // A length that is not a whole number of frames reads as silence.
        assert_eq!(read_pyramid(&table[..table.len() - 1], 0, 0.5, 0.3), 0.0);
    }

    #[test]
    fn sixteen_frames_read_as_they_always_did() {
        let t = bank().table(5);
        for (p, ph) in [(0.0f32, 0.1f64), (0.37, 0.5), (1.0, 0.9)] {
            assert_eq!(t.read(3, p, ph), read_pyramid(t.pyramid(), 3, p, ph));
        }
    }
}
