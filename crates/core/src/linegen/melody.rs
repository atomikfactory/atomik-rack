//! The melody generator (see the module documentation of [`super`]).
//!
//! A melody is built from a **motif** (one to four bars of rhythm and small moves in scale
//! degrees) that repeats through each four-bar phrase and through the phrases, every repetition
//! placed by the **contour** and varied a little (a note dropped, the last move changed). The
//! pitches live in scale-degree space inside the range, so every note is in the scale and in the
//! range. Then, in this order:
//!
//! 1. leaps are capped at a fifth in degrees, and a leap of a third or more is followed by a
//!    step back the other way (leap recovery);
//! 2. the last note of every phrase moves to a stable degree: the tonic, the third or the fifth
//!    of the scale (only the tonic for the last phrase), a chord tone of the chord under it when
//!    there is one;
//! 3. a note on a strong beat moves to the nearest tone of the chord under it with the
//!    probability `chord_tone_weight` (on the first beat of a bar; on the other beats a little
//!    less often).
//!
//! The rhythm is chosen by the same density rule as the bassline (a higher density only adds
//! notes); nothing here uses a function of floating point whose last digit differs between
//! platforms.

use super::{
    ChordSpan, LineNote, MAX_STEPS, Rng, chord_at, chord_mask, jitter, mix, normalise_chords,
    ordered, permille,
};
use crate::theory::Scale;

/// The shape of the melody over its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Contour {
    /// From the low part of the range to the high part.
    Rising,
    /// From the high part to the low part.
    Falling,
    /// Up to the middle of the melody and back down.
    Arch,
    /// Up and down twice in every phrase.
    Wave,
    /// Around the middle of the range.
    Static,
}

impl Contour {
    /// Every contour, in the order of the tool's list.
    pub const ALL: [Contour; 5] = [
        Contour::Rising,
        Contour::Falling,
        Contour::Arch,
        Contour::Wave,
        Contour::Static,
    ];

    /// The stable id: `rising`, `falling`, `arch`, `wave`, `static`.
    pub fn id(self) -> &'static str {
        match self {
            Contour::Rising => "rising",
            Contour::Falling => "falling",
            Contour::Arch => "arch",
            Contour::Wave => "wave",
            Contour::Static => "static",
        }
    }

    /// The contour with this id.
    pub fn from_id(id: &str) -> Option<Contour> {
        Contour::ALL.into_iter().find(|c| c.id() == id)
    }
}

/// How the notes sit in the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feel {
    /// On the beats and the eighths between them.
    Straight,
    /// Mostly off the beat: offbeat eighths and the sixteenth before a beat.
    Syncopated,
}

impl Feel {
    /// Both feels.
    pub const ALL: [Feel; 2] = [Feel::Straight, Feel::Syncopated];

    /// The stable id: `straight` or `syncopated`.
    pub fn id(self) -> &'static str {
        match self {
            Feel::Straight => "straight",
            Feel::Syncopated => "syncopated",
        }
    }

    /// The feel with this id.
    pub fn from_id(id: &str) -> Option<Feel> {
        Feel::ALL.into_iter().find(|f| f.id() == id)
    }
}

/// What a melody needs besides the chords (which may be empty).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MelodyOptions {
    /// The scale every note is in.
    pub scale: Scale,
    /// The lowest key (the two ends are put in order).
    pub low: u8,
    /// The highest key.
    pub high: u8,
    /// The contour.
    pub contour: Contour,
    /// How busy, `0..=1`: 0 is one note a bar, 1 is mostly eighths.
    pub density: f32,
    /// Bars of the motif that repeats, `1..=4`; 0 writes every bar fresh.
    pub motif_bars: u32,
    /// How strongly strong beats go to chord tones, `0..=1`.
    pub chord_tone_weight: f32,
    /// The rhythmic feel.
    pub feel: Feel,
    /// The seed.
    pub seed: u64,
    /// Steps in a bar (a bar of 4/4 is 16).
    pub steps_per_bar: u32,
    /// The length of the line in steps.
    pub total_steps: u32,
}

/// One note of a motif: where it falls and how far it is from the first note, in degrees.
#[derive(Debug, Clone, Copy)]
struct MotifNote {
    bar: u32,
    step: u32,
    rel: i32,
}

/// One note of the melody while it is being shaped.
#[derive(Debug, Clone, Copy)]
struct Ev {
    step: u32,
    /// The index in the list of keys of the range and scale.
    idx: i32,
    phrase: u32,
    end: bool,
}

fn tri(pm: i64) -> i64 {
    1000 - (2 * pm - 1000).abs()
}

/// Where the melody sits in the range, in thousandths: `pos` is the place in the whole melody,
/// `phrase` the place in the phrase.
fn contour_frac(c: Contour, pos: i64, phrase: i64) -> i64 {
    match c {
        Contour::Rising => 200 + 600 * pos / 1000,
        Contour::Falling => 800 - 600 * pos / 1000,
        Contour::Arch => 200 + 600 * tri(pos) / 1000,
        Contour::Wave => 200 + 600 * tri(phrase * 2 % 1000) / 1000,
        Contour::Static => 500,
    }
}

/// The level of a step of a motif bar as a candidate note (thousandths), always `Some`.
fn slot_level(feel: Feel, s: u32, bar: u32) -> i64 {
    match feel {
        Feel::Straight => {
            if s == 0 {
                -1
            } else if s.is_multiple_of(4) {
                0
            } else if s.is_multiple_of(2) {
                1000
            } else {
                2000
            }
        }
        Feel::Syncopated => {
            if s == 0 {
                if bar == 0 { -1 } else { 400 }
            } else {
                match (s % 8, s % 4) {
                    (6, _) => 0,
                    (2, _) => 300,
                    (_, 3) => 800,
                    (_, 0) => 1100,
                    _ => 2000,
                }
            }
        }
    }
}

/// The next move in degrees: mostly steps, sometimes a repeat or a leap; after a leap a step the
/// other way; pulled gently back to where the motif began.
fn next_move(rng: &mut Rng, rel: i32, last: i32) -> i32 {
    if last.abs() >= 3 {
        return -last.signum() * (1 + rng.below(2) as i32);
    }
    let size = match rng.below(100) {
        0..8 => 0,
        8..54 => 1,
        54..82 => 2,
        82..94 => 3,
        _ => 4,
    };
    if size == 0 {
        return 0;
    }
    let p_up = (50 - 8 * rel.clamp(-3, 3)).clamp(20, 80) as u64;
    if rng.chance(p_up) { size } else { -size }
}

/// A motif of `bars` bars.
fn motif(o: &MelodyOptions, spb: u32, bars: u32, stream: u64, threshold: i64) -> Vec<MotifNote> {
    let mut rng = Rng::new(o.seed, 0x4D0 + stream);
    let mut out: Vec<MotifNote> = Vec::new();
    let (mut rel, mut last) = (0, 0);
    for bar in 0..bars {
        for s in 0..spb {
            let base = slot_level(o.feel, s, bar);
            let at = (stream << 24) | (u64::from(bar) << 12) | u64::from(s);
            if base >= 0 && base + jitter(mix(o.seed, at, 7)) >= threshold {
                continue;
            }
            if !out.is_empty() {
                last = next_move(&mut rng, rel, last);
                rel += last;
            }
            out.push(MotifNote { bar, step: s, rel });
        }
    }
    out
}

/// The pitch classes of the stable degrees (tonic, third, fifth of the scale; the tonic alone
/// when `tonic_only`).
fn stable_mask(scale: Scale, tonic_only: bool) -> u16 {
    let root = u16::from(scale.root);
    let pcs: Vec<u16> = if tonic_only {
        vec![0]
    } else if scale.is_chromatic() {
        vec![0, 4, 7]
    } else {
        [0, 2, 4]
            .iter()
            .filter_map(|i| scale.kind.intervals().get(*i))
            .map(|i| u16::from(*i))
            .collect()
    };
    pcs.iter().fold(0, |m, i| m | 1 << ((root + i) % 12))
}

/// The index in `idxs` nearest to a pitch, weighing the distance to `raw` twice the distance to
/// `prev` (the lower on a tie).
fn nearest(idxs: &[i32], raw: i32, prev: i32) -> Option<i32> {
    idxs.iter()
        .copied()
        .min_by_key(|c| (2 * (c - raw).abs() + (c - prev).abs(), *c))
}

/// The melody over `chords` (which may be empty; see [`MelodyOptions`]); the notes are sorted by
/// start and never overlap.
pub fn melody(chords: &[ChordSpan], o: &MelodyOptions) -> Vec<LineNote> {
    let total = o.total_steps.min(MAX_STEPS);
    let (lo, hi) = ordered(o.low, o.high);
    let keys = o.scale.keys_in(lo, hi);
    if total == 0 || keys.is_empty() {
        return Vec::new();
    }
    let n = keys.len() as i32;
    let spb = o.steps_per_bar.clamp(4, 64);
    let spans = normalise_chords(chords, total);
    let bars = total.div_ceil(spb);
    let unit = if o.motif_bars == 0 {
        1
    } else {
        o.motif_bars.clamp(1, 4).min(bars)
    };
    let phrase_bars = (if o.motif_bars == 0 {
        4
    } else {
        unit * 4u32.div_ceil(unit)
    })
    .min(bars);
    let phrases = bars.div_ceil(phrase_bars);
    let threshold = permille(o.density) * 2;
    let shared = (o.motif_bars > 0).then(|| motif(o, spb, unit, 0, threshold));

    // The notes, placed by the contour and varied.
    let mut evs: Vec<Ev> = Vec::new();
    for p in 0..phrases {
        let reps = phrase_bars.div_ceil(unit);
        for k in 0..reps {
            let base_bar = p * phrase_bars + k * unit;
            if base_bar >= bars || base_bar >= (p + 1) * phrase_bars {
                break;
            }
            let fresh;
            let notes: &[MotifNote] = match &shared {
                Some(m) => m,
                None => {
                    fresh = motif(o, spb, unit, 1 + u64::from(base_bar), threshold);
                    &fresh
                }
            };
            let (min, max) = notes
                .iter()
                .fold((0, 0), |(a, b), m| (a.min(m.rel), b.max(m.rel)));
            let pos = i64::from(base_bar) * 1000 / i64::from(bars);
            let in_phrase = i64::from(base_bar - p * phrase_bars) * 1000 / i64::from(phrase_bars);
            let frac = contour_frac(o.contour, pos, in_phrase);
            let anchor = (frac * i64::from(n - 1) / 1000) as i32 - (min + max) / 2;
            let first = p == 0 && k == 0;
            let mut vary = Rng::new(o.seed, 0x1000 + u64::from(p) * 64 + u64::from(k));
            let change_last = !first && vary.chance(40);
            let shift = (if vary.chance(50) { 1 } else { -1 }) * (1 + vary.below(2) as i32);
            let count = notes.len();
            for (i, m) in notes.iter().enumerate() {
                let step = (base_bar + m.bar) * spb + m.step;
                if step >= total {
                    continue;
                }
                if !first && m.bar + m.step > 0 && mix(o.seed, u64::from(step), 9) % 100 < 8 {
                    continue;
                }
                let rel = m.rel
                    + if change_last && i + 1 == count {
                        shift
                    } else {
                        0
                    };
                evs.push(Ev {
                    step,
                    idx: (anchor + rel).clamp(0, n - 1),
                    phrase: p,
                    end: false,
                });
            }
        }
    }
    for p in 0..phrases {
        if let Some(e) = evs.iter_mut().rev().find(|e| e.phrase == p) {
            e.end = true;
        }
    }

    // 1. Leaps capped, leap recovery.
    for i in 1..evs.len() {
        if evs[i].end {
            continue;
        }
        let prev = evs[i - 1].idx;
        let mut d = evs[i].idx - prev;
        if d.abs() > 4 {
            d = 4 * d.signum();
        }
        if i >= 2 && evs[i - 2].phrase == evs[i].phrase {
            let before = prev - evs[i - 2].idx;
            if before.abs() >= 3 {
                let back = -before.signum();
                d = if d.signum() == back {
                    back * d.abs().min(2)
                } else {
                    back
                };
            }
        }
        evs[i].idx = (prev + d).clamp(0, n - 1);
    }

    // 2. Phrase endings on stable degrees.
    let idx_where = |mask: u16| -> Vec<i32> {
        (0..n)
            .filter(|i| mask & (1 << (keys[*i as usize] % 12)) != 0)
            .collect()
    };
    for i in 0..evs.len() {
        if !evs[i].end {
            continue;
        }
        let stable = idx_where(stable_mask(o.scale, evs[i].phrase + 1 == phrases));
        let chord = chord_at(&spans, evs[i].step).map(|c| chord_mask(c.chord));
        let with_chord: Vec<i32> = match chord {
            Some(m) => stable
                .iter()
                .copied()
                .filter(|c| m & (1 << (keys[*c as usize] % 12)) != 0)
                .collect(),
            None => Vec::new(),
        };
        let pool = if with_chord.is_empty() {
            &stable
        } else {
            &with_chord
        };
        let prev = if i > 0 { evs[i - 1].idx } else { evs[i].idx };
        if let Some(c) = nearest(pool, evs[i].idx, prev) {
            evs[i].idx = c;
        }
    }

    // 3. Strong beats on chord tones.
    let weight = permille(o.chord_tone_weight);
    for i in 0..evs.len() {
        if evs[i].end {
            continue;
        }
        let step = evs[i].step;
        let chance = if step.is_multiple_of(spb) {
            weight
        } else if step.is_multiple_of(4) {
            weight * 6 / 10
        } else {
            0
        };
        if chance == 0 || (mix(o.seed, u64::from(step), 5) % 1000) as i64 >= chance {
            continue;
        }
        let Some(span) = chord_at(&spans, step) else {
            continue;
        };
        let mask = chord_mask(span.chord);
        let tones = idx_where(mask);
        let prev = if i > 0 { evs[i - 1].idx } else { evs[i].idx };
        if let Some(c) = nearest(&tones, evs[i].idx, prev) {
            evs[i].idx = c;
        }
    }

    // The notes.
    let mut out = Vec::with_capacity(evs.len());
    for (i, e) in evs.iter().enumerate() {
        let next = evs.get(i + 1).map_or(total, |x| x.step);
        let gap = next.min(total) - e.step;
        let len = gap.min(if e.end { 12 } else { 8 });
        let base: i64 = if e.end {
            96
        } else if e.step.is_multiple_of(spb) {
            98
        } else if e.step.is_multiple_of(4) {
            90
        } else {
            80
        };
        let vel = base + (mix(o.seed, u64::from(e.step), 6) % 9) as i64 - 4;
        out.push(LineNote {
            start: e.step,
            len: len.max(1),
            key: keys[e.idx as usize],
            vel: vel.clamp(1, 127) as u8,
        });
    }
    out
}
