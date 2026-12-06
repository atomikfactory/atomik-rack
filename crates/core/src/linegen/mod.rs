//! Generated lines: a **bassline** under a chord timeline and a **melody** in a scale, as pure
//! seeded functions. Nothing here knows about clips, the UI or the engine: the caller turns the
//! returned notes into a clip.
//!
//! * **Time.** Positions and lengths are in sixteenth notes from the first step of the line
//!   (integers, so the same inputs give the same notes on every platform); a quarter note is
//!   [`STEPS_PER_BEAT`] steps. A bar is `steps_per_bar` steps long and the first bar starts at
//!   step 0.
//! * **Chords.** A [`ChordSpan`] is a chord over a range of steps. [`normalise_chords`] sorts a
//!   timeline, cuts overlaps (the earlier chord ends where the next starts) and cuts it to the
//!   length of the line; a gap between chords is a rest for the bass.
//! * **Seeds.** The same seed and options always give the same notes. Which notes exist at a
//!   given density is chosen with a per-position hash that does not depend on the density, so a
//!   higher density only ever **adds** onsets: the note count never goes down when the density
//!   goes up.
//! * **Bass.** [`bassline`]: six patterns, roots on chord changes, approach notes into the next
//!   chord for the walking pattern, always inside the range, never across a chord change.
//! * **Melody.** [`melody`]: in the scale, a contour, a motif that repeats with variation, strong
//!   beats on chord tones by a weight, steps over leaps with leap recovery, phrases that end on a
//!   stable degree.

mod bassline;
mod melody;
#[cfg(test)]
mod tests;

pub use bassline::{BassOptions, BassPattern, bassline};
pub use melody::{Contour, Feel, MelodyOptions, melody};

use crate::progression::Chord;

/// Steps (sixteenth notes) in a quarter note.
pub const STEPS_PER_BEAT: u32 = 4;

/// The longest line generated, in steps (256 bars of 4/4); a longer request is cut.
pub const MAX_STEPS: u32 = 16 * 256;

/// One generated note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineNote {
    /// The first step.
    pub start: u32,
    /// The length in steps (at least 1).
    pub len: u32,
    /// The MIDI key.
    pub key: u8,
    /// The velocity, `1..=127`.
    pub vel: u8,
}

/// A chord over `[start, start + len)` steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChordSpan {
    /// The first step.
    pub start: u32,
    /// The length in steps.
    pub len: u32,
    /// The chord.
    pub chord: Chord,
}

impl ChordSpan {
    /// The first step after the chord.
    pub fn end(&self) -> u32 {
        self.start.saturating_add(self.len)
    }
}

/// Sorts a chord timeline by start, lets each chord end where the next one starts, cuts it to
/// `total` steps and drops what is left empty. A gap stays a gap.
pub fn normalise_chords(chords: &[ChordSpan], total: u32) -> Vec<ChordSpan> {
    let mut sorted: Vec<ChordSpan> = chords.iter().copied().filter(|c| c.len > 0).collect();
    sorted.sort_by_key(|c| c.start);
    let mut out = Vec::with_capacity(sorted.len());
    for (i, c) in sorted.iter().enumerate() {
        let mut end = c.end().min(total);
        if let Some(next) = sorted.get(i + 1) {
            end = end.min(next.start);
        }
        if c.start < end {
            out.push(ChordSpan {
                start: c.start,
                len: end - c.start,
                chord: c.chord,
            });
        }
    }
    out
}

/// The chord that holds at `step` in a normalised timeline.
pub(crate) fn chord_at(spans: &[ChordSpan], step: u32) -> Option<&ChordSpan> {
    let i = spans.partition_point(|c| c.start <= step);
    i.checked_sub(1)
        .map(|i| &spans[i])
        .filter(|c| step < c.end())
}

/// The pitch classes of a chord as a 12-bit mask (its tones and its slash bass).
pub(crate) fn chord_mask(chord: Chord) -> u16 {
    let mut mask = 0u16;
    for i in chord.kind.intervals() {
        mask |= 1 << ((u16::from(chord.root) + u16::from(*i)) % 12);
    }
    if let Some(b) = chord.bass {
        mask |= 1 << (b % 12);
    }
    mask
}

/// splitmix64 as a stream: a musical random sequence for the generators, not cryptographic. The
/// stream number keeps the sequences of different parts (motif, variation...) apart for one seed.
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64, stream: u64) -> Self {
        Self(mix(seed, stream, 0x51_7C_C1_B7))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        finish(self.0)
    }

    /// A value in `0..n` (0 for an empty range).
    pub(crate) fn below(&mut self, n: u64) -> u64 {
        if n == 0 { 0 } else { (self.next() >> 11) % n }
    }

    /// Whether a roll of 100 lands under `pct`.
    pub(crate) fn chance(&mut self, pct: u64) -> bool {
        self.below(100) < pct
    }
}

fn finish(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// A hash of `(seed, a, b)`: the same position always gets the same value, whatever else is in
/// the line.
pub(crate) fn mix(seed: u64, a: u64, b: u64) -> u64 {
    finish(
        seed.wrapping_add(0x9E37_79B9_7F4A_7C15)
            ^ a.wrapping_mul(0xD6E8_FEB8_6659_FD93)
            ^ b.wrapping_mul(0xA076_1D64_78BD_642F),
    )
}

/// A per-position jitter in `0..900` (thousandths of a level) from a hash.
pub(crate) fn jitter(h: u64) -> i64 {
    ((h >> 11) % 1000) as i64 * 9 / 10
}

/// A density as thousandths, `0..=1000` (not a number reads as 0.5).
pub(crate) fn permille(x: f32) -> i64 {
    if x.is_nan() {
        500
    } else {
        (x.clamp(0.0, 1.0) * 1000.0).round() as i64
    }
}

/// The first of the two keys ordered, both clamped to the MIDI range.
pub(crate) fn ordered(a: u8, b: u8) -> (u8, u8) {
    let (a, b) = (a.min(127), b.min(127));
    (a.min(b), a.max(b))
}
