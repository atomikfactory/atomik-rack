//! The bassline generator (see the module documentation of [`super`]).
//!
//! For every chord of the timeline the pattern picks onsets, always one on the chord's first
//! step (the root, or the slash bass of the chord), and the others by a per-position score that
//! the density lets through: a higher density only adds onsets. A note ends at the next onset or
//! at the end of its chord, so nothing crosses a chord change. Pitches come from the chord and
//! stay inside the range; a chord with no tone in the range is a rest.

use super::{
    ChordSpan, LineNote, MAX_STEPS, Rng, chord_mask, jitter, mix, normalise_chords, ordered,
    permille,
};
use crate::progression::Chord;

/// The shapes of bassline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BassPattern {
    /// The root, repeated as often as the density says.
    Root,
    /// The root, with the fifth on the even beats.
    RootFifth,
    /// The root, jumping an octave on the offbeat eighths.
    Octave,
    /// Chord tones on the beats leading by step, passing notes on the offbeats at higher
    /// densities, and an approach note a semitone from the next chord's root.
    Walking,
    /// Offbeats and anticipations: a note just before the next chord that already plays its
    /// root.
    Syncopated,
    /// Plays where the kick plays (the kick onsets are given), and always on a chord change.
    FollowKick,
}

impl BassPattern {
    /// Every pattern, in the order of the tool's list.
    pub const ALL: [BassPattern; 6] = [
        BassPattern::Root,
        BassPattern::RootFifth,
        BassPattern::Octave,
        BassPattern::Walking,
        BassPattern::Syncopated,
        BassPattern::FollowKick,
    ];

    /// The stable id: `root`, `root-fifth`, `octave`, `walking`, `syncopated`, `follow-kick`.
    pub fn id(self) -> &'static str {
        match self {
            BassPattern::Root => "root",
            BassPattern::RootFifth => "root-fifth",
            BassPattern::Octave => "octave",
            BassPattern::Walking => "walking",
            BassPattern::Syncopated => "syncopated",
            BassPattern::FollowKick => "follow-kick",
        }
    }

    /// The pattern with this id.
    pub fn from_id(id: &str) -> Option<BassPattern> {
        BassPattern::ALL.into_iter().find(|p| p.id() == id)
    }
}

/// What a bassline needs besides the chords.
#[derive(Debug, Clone, PartialEq)]
pub struct BassOptions {
    /// The pattern.
    pub pattern: BassPattern,
    /// The lowest key (the two ends are put in order).
    pub low: u8,
    /// The highest key.
    pub high: u8,
    /// How busy, `0..=1`: 0 is a note per chord, 1 is the busiest the pattern gets.
    pub density: f32,
    /// The seed.
    pub seed: u64,
    /// Steps in a bar (a bar of 4/4 is 16).
    pub steps_per_bar: u32,
    /// The length of the line in steps.
    pub total_steps: u32,
    /// The steps the kick plays on (for [`BassPattern::FollowKick`]), ascending.
    pub kick: Vec<u32>,
}

struct Range {
    lo: u8,
    hi: u8,
    home: i32,
}

impl Range {
    fn has(&self, k: i32) -> bool {
        (i32::from(self.lo)..=i32::from(self.hi)).contains(&k)
    }
}

/// The pitch class the bass plays for a chord: its slash bass or its root.
fn bass_pc(c: Chord) -> u8 {
    c.bass.unwrap_or(c.root) % 12
}

/// The pitch class of the chord's fifth (the perfect one, else the flat or the sharp one).
fn fifth_pc(c: Chord) -> u8 {
    let iv = c.kind.intervals();
    let i = if iv.contains(&7) {
        7
    } else if iv.contains(&6) {
        6
    } else if iv.contains(&8) {
        8
    } else {
        7
    };
    (c.root + i) % 12
}

/// The key of pitch class `pc` in `lo..=hi` nearest to `target` (the lower one on a tie).
fn nearest_with_pc(pc: u8, target: i32, lo: u8, hi: u8) -> Option<u8> {
    (lo..=hi)
        .filter(|k| k % 12 == pc)
        .min_by_key(|k| (i32::from(*k) - target).abs())
}

fn root_key(c: Chord, r: &Range) -> Option<u8> {
    nearest_with_pc(bass_pc(c), r.home, r.lo, r.hi)
}

/// The fifth above the root key (below it when the range ends first), else the root.
fn fifth_key(c: Chord, root: u8, r: &Range) -> u8 {
    let up = (i32::from(fifth_pc(c)) - i32::from(bass_pc(c))).rem_euclid(12);
    let k = i32::from(root) + up;
    if r.has(k) {
        return k as u8;
    }
    let k = k - 12;
    if r.has(k) { k as u8 } else { root }
}

fn octave_key(root: u8, r: &Range) -> u8 {
    if r.has(i32::from(root) + 12) {
        root + 12
    } else if r.has(i32::from(root) - 12) {
        root - 12
    } else {
        root
    }
}

/// The level of a step as a candidate onset (thousandths; lower gets in at a lower density),
/// `None` when the pattern never plays there.
fn level(o: &BassOptions, s: u32, sp: &ChordSpan, spb: u32) -> Option<i64> {
    match o.pattern {
        BassPattern::Root | BassPattern::RootFifth | BassPattern::Octave => {
            if s.is_multiple_of(spb) {
                Some(0)
            } else if s.is_multiple_of(4) {
                Some(1000)
            } else if s.is_multiple_of(2) {
                Some(2000)
            } else {
                None
            }
        }
        BassPattern::Walking => {
            let half = spb / 2;
            if s.is_multiple_of(spb) {
                Some(0)
            } else if half > 0 && s.is_multiple_of(half) {
                Some(500)
            } else if s.is_multiple_of(4) {
                Some(1000)
            } else if s % 4 == 2 {
                Some(2200)
            } else {
                None
            }
        }
        BassPattern::Syncopated => {
            if sp.len >= 6 && s + 2 == sp.end() {
                Some(400)
            } else if s.is_multiple_of(spb) {
                Some(300)
            } else {
                Some(match s % 4 {
                    2 => 800,
                    3 => 1500,
                    0 => 1700,
                    _ => 2500,
                })
            }
        }
        BassPattern::FollowKick => o
            .kick
            .binary_search(&s)
            .ok()
            .map(|_| if s.is_multiple_of(4) { 200 } else { 600 }),
    }
}

/// The onsets of one chord: its first step, then every candidate the density lets through.
fn onsets(o: &BassOptions, sp: &ChordSpan, spb: u32, threshold: i64) -> Vec<u32> {
    let mut v = vec![sp.start];
    for s in sp.start + 1..sp.end() {
        if let Some(base) = level(o, s, sp, spb)
            && base + jitter(mix(o.seed, u64::from(s), 1)) < threshold
        {
            v.push(s);
        }
    }
    v
}

/// A walking line over `onsets`: the pitches (`None` for a rest). Chord tones on the beats,
/// passing notes a semitone from the next beat, and an approach note into the next chord.
fn walk(
    c: Chord,
    onsets: &[u32],
    next_pc: Option<u8>,
    prev: Option<u8>,
    r: &Range,
    rng: &mut Rng,
) -> Vec<Option<u8>> {
    let mask = chord_mask(c);
    let tones: Vec<u8> = (r.lo..=r.hi)
        .filter(|k| mask & (1 << (k % 12)) != 0)
        .collect();
    let n = onsets.len();
    let mut out: Vec<Option<u8>> = vec![None; n];
    if tones.is_empty() || n == 0 {
        return out;
    }
    let near = prev.map_or(r.home, i32::from);
    let nearest_tone = |t: i32| {
        tones
            .iter()
            .copied()
            .min_by_key(|k| (i32::from(*k) - t).abs())
    };
    let first = nearest_with_pc(bass_pc(c), near, r.lo, r.hi).or_else(|| nearest_tone(near));
    out[0] = first;
    let Some(mut cur) = first else {
        return out;
    };
    let mut dir: i32 = if rng.chance(50) { 1 } else { -1 };
    // The beats first.
    for j in 1..n {
        if !onsets[j].is_multiple_of(4) {
            continue;
        }
        let mut cands: Vec<u8> = tones
            .iter()
            .copied()
            .filter(|k| *k != cur && (i32::from(*k) - i32::from(cur)).abs() <= 7)
            .collect();
        if cands.is_empty() {
            cands = tones.iter().copied().filter(|k| *k != cur).collect();
        }
        if cands.is_empty() {
            out[j] = Some(cur);
            continue;
        }
        let ahead: Vec<u8> = cands
            .iter()
            .copied()
            .filter(|k| (i32::from(*k) - i32::from(cur)).signum() == dir)
            .collect();
        let mut pool = if !ahead.is_empty() && rng.chance(75) {
            ahead
        } else {
            cands
        };
        pool.sort_by_key(|k| ((i32::from(*k) - i32::from(cur)).abs(), *k));
        let i = if rng.chance(55) {
            0
        } else {
            rng.below(pool.len() as u64) as usize
        };
        let new = pool[i];
        dir = (i32::from(new) - i32::from(cur)).signum();
        if rng.chance(15) {
            dir = -dir;
        }
        cur = new;
        out[j] = Some(cur);
    }
    // Passing notes: a semitone from the next beat, on the side the line comes from.
    for j in 1..n {
        if onsets[j].is_multiple_of(4) {
            continue;
        }
        let p = out[j - 1].unwrap_or(cur);
        let target = out[j + 1..].iter().flatten().next().copied();
        out[j] = Some(match target {
            Some(t) => {
                let side = if p < t {
                    -1
                } else if p > t || rng.chance(50) {
                    1
                } else {
                    -1
                };
                let k = i32::from(t) + side;
                if r.has(k) { k as u8 } else { p }
            }
            None => p,
        });
    }
    // The approach into the next chord: a semitone from its root.
    if let (Some(np), true) = (next_pc, n >= 2) {
        let from = out[n - 2].unwrap_or(cur);
        if let Some(nr) = nearest_with_pc(np, i32::from(from), r.lo, r.hi) {
            let below = i32::from(nr) - 1;
            let above = i32::from(nr) + 1;
            let want_below = from < nr || (from == nr && rng.chance(50));
            let pick = if want_below && r.has(below) {
                Some(below)
            } else if r.has(above) {
                Some(above)
            } else if r.has(below) {
                Some(below)
            } else {
                None
            };
            if let Some(k) = pick {
                out[n - 1] = Some(k as u8);
            }
        }
    }
    out
}

/// The pitches of the onsets of a chord for the patterns that are not walking.
fn pitches(
    o: &BassOptions,
    spans: &[ChordSpan],
    i: usize,
    on: &[u32],
    r: &Range,
) -> Vec<Option<u8>> {
    let sp = &spans[i];
    let c = sp.chord;
    let next = spans.get(i + 1);
    let root = root_key(c, r);
    on.iter()
        .enumerate()
        .map(|(j, s)| {
            let root = root?;
            let off = s - sp.start;
            let roll = mix(o.seed, u64::from(*s), 2) % 100;
            Some(match o.pattern {
                _ if j == 0 => root,
                BassPattern::RootFifth if off.is_multiple_of(4) && (off / 4) % 2 == 1 => {
                    fifth_key(c, root, r)
                }
                BassPattern::Octave if off % 4 == 2 => octave_key(root, r),
                BassPattern::Syncopated => match next {
                    // The anticipation: the note before the change already plays the next root.
                    Some(n) if *s + 2 == sp.end() && sp.end() == n.start => {
                        root_key(n.chord, r).unwrap_or(root)
                    }
                    _ if roll < 62 => root,
                    _ if roll < 80 => fifth_key(c, root, r),
                    _ => octave_key(root, r),
                },
                BassPattern::FollowKick => {
                    if roll < 80 {
                        root
                    } else if roll < 90 {
                        fifth_key(c, root, r)
                    } else {
                        octave_key(root, r)
                    }
                }
                _ => root,
            })
        })
        .collect()
}

/// The bassline for `chords` (see [`BassOptions`]); the notes are sorted by start and never
/// overlap.
pub fn bassline(chords: &[ChordSpan], o: &BassOptions) -> Vec<LineNote> {
    let total = o.total_steps.min(MAX_STEPS);
    let (lo, hi) = ordered(o.low, o.high);
    let r = Range {
        lo,
        hi,
        home: i32::from(lo) + 6,
    };
    let spb = o.steps_per_bar.clamp(4, 64);
    let spans = normalise_chords(chords, total);
    let threshold = permille(o.density) * 39 / 10;
    let mut notes = Vec::new();
    let mut prev: Option<u8> = None;
    for (i, sp) in spans.iter().enumerate() {
        let on = onsets(o, sp, spb, threshold);
        let keys: Vec<Option<u8>> = if o.pattern == BassPattern::Walking {
            let mut rng = Rng::new(o.seed, i as u64);
            let next = spans.get(i + 1).map(|n| bass_pc(n.chord));
            walk(sp.chord, &on, next, prev, &r, &mut rng)
        } else {
            pitches(o, &spans, i, &on, &r)
        };
        for (j, s) in on.iter().enumerate() {
            let end = on.get(j + 1).copied().unwrap_or_else(|| sp.end());
            let gap = end - s;
            let len = match o.pattern {
                BassPattern::Syncopated => gap.min(4),
                BassPattern::FollowKick => gap.min(3),
                _ => gap,
            };
            let Some(key) = keys[j] else {
                continue;
            };
            let base: u32 = if j == 0 {
                104
            } else if s.is_multiple_of(spb) {
                100
            } else if s.is_multiple_of(4) {
                94
            } else {
                84
            };
            let vel = base - (mix(o.seed, u64::from(*s), 3) % 8) as u32;
            notes.push(LineNote {
                start: *s,
                len: len.max(1),
                key,
                vel: vel.clamp(1, 127) as u8,
            });
            prev = Some(key);
        }
    }
    notes
}
