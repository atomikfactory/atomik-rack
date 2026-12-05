//! The drum generator played offline: the notes it would play over some bars, as a list.
//!
//! [`render_hits`] writes a pattern with [`generate_pattern`] (style, density, seed) and then
//! plays it bar by bar through the same rules the device runs on the audio thread
//! ([`hit_velocity`]: variation, ghost notes, fills, accent), so what the assistant drafts is what
//! the device would play with those settings. A pure function of its arguments: the same seed
//! gives the same hits on every machine.

use atomik_device_sdk::{DRUM_LANES, DrumLane, DrumPattern, DrumRole, MAX_STEPS};

use super::algo::{Meter, Tuning, hit_velocity};
use super::generate::{DrumStyle, generate_pattern};
use crate::note_clock::{Grid, seed_mix};

/// The most bars [`render_hits`] plays.
pub const MAX_RENDER_BARS: u32 = 64;

/// What [`render_hits`] plays.
#[derive(Debug, Clone, PartialEq)]
pub struct DrumSpec {
    /// The starting rhythm.
    pub style: DrumStyle,
    /// How many 4/4 bars to play (`1..=`[`MAX_RENDER_BARS`]).
    pub bars: u32,
    /// `-1..=1`: thins the hits (below zero) or adds some (above).
    pub density: f64,
    /// `0..=1`: how often a bar moves hits a step and gains ghost notes.
    pub variation: f64,
    /// Every n-th bar ends in a fill (`0` is none).
    pub fill_every: u32,
    /// `0..=1` of the last bar a fill covers.
    pub fill_amount: f64,
    /// `0..=1`: how much the strong positions are pushed.
    pub accent: f64,
    /// Swing in percent of a step, `0..=75` (`0` is straight).
    pub swing: u8,
    /// The key of each lane, at most sixteen; the role of a lane is the role of its key in the
    /// usual drum-kit layout. Empty is the default kit (keys 36 to 51).
    pub kit: Vec<u8>,
    /// Draws every chance.
    pub seed: u32,
}

impl Default for DrumSpec {
    fn default() -> Self {
        Self {
            style: DrumStyle::default(),
            bars: 4,
            density: 0.0,
            variation: 0.25,
            fill_every: 0,
            fill_amount: 0.25,
            accent: 0.0,
            swing: 0,
            kit: Vec::new(),
            seed: 1,
        }
    }
}

/// One hit: ticks from the start of the render (15 360 to the quarter note).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumHit {
    /// Where the hit starts.
    pub tick: i64,
    /// How long it sounds.
    pub length: i64,
    /// The key of the lane.
    pub key: u8,
    /// The velocity, `1..=127`.
    pub velocity: u8,
}

/// The hit length, in percent of a step (the device's default gate).
const GATE_PERCENT: f64 = 25.0;

/// The hits of `spec`, ordered by start then key. The pattern is as long as the render up to four
/// bars (so its own fill lands at the end of those), then repeats; variation and fills run bar by
/// bar over the whole render.
pub fn render_hits(spec: &DrumSpec) -> Vec<DrumHit> {
    let bars = spec.bars.clamp(1, MAX_RENDER_BARS);
    // The pattern is large (about 150 KB): it lives on the heap, `generate_pattern` takes it by
    // reference.
    let mut base = Box::new(DrumPattern::default());
    base.swing = spec.swing.min(75);
    base.length = (16 * bars.min(4)).min(MAX_STEPS as u32) as u8;
    for (i, lane) in base.lanes.iter_mut().enumerate() {
        match spec.kit.get(i) {
            Some(&key) => {
                let key = key.min(127);
                *lane = DrumLane {
                    key,
                    role: DrumRole::for_key(key),
                    mute: false,
                };
            }
            None if !spec.kit.is_empty() => lane.mute = true,
            None => {}
        }
    }
    let density = if spec.density.is_finite() {
        spec.density.clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let written = Box::new(generate_pattern(
        &base,
        spec.style,
        density,
        u64::from(spec.seed),
    ));
    let tuning = Tuning {
        // The density is already in the written pattern.
        density: 0.0,
        variation: spec.variation.clamp(0.0, 1.0),
        fill_every: spec.fill_every.min(64),
        fill_amount: spec.fill_amount.clamp(0.0, 1.0),
        accent: spec.accent.clamp(0.0, 1.0),
        vel_scale: 1.0,
        seed_mix: seed_mix(u64::from(spec.seed), 0),
    };
    let meter = Meter::new(4, 4);
    let grid = Grid {
        s: written.resolution.step_ticks(),
        swing: written.swing,
    };
    let steps_per_bar = 4 * atomik_core::PPQ / i64::from(grid.s);
    let mut hits = Vec::new();
    for k in 0..i64::from(bars) * steps_per_bar {
        let tick = grid.start(k);
        let end = grid.gate_end(tick, k, GATE_PERCENT);
        for lane in 0..DRUM_LANES {
            if written.lanes[lane].mute {
                continue;
            }
            let velocity = hit_velocity(&written, lane, k, grid, &tuning, &meter);
            if velocity > 0 {
                hits.push(DrumHit {
                    tick: tick as i64,
                    length: ((end - tick) as i64).max(1),
                    key: written.lanes[lane].key,
                    velocity,
                });
            }
        }
    }
    hits.sort_by_key(|h| (h.tick, h.key));
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_core::PPQ;

    fn spec(style: DrumStyle, seed: u32) -> DrumSpec {
        DrumSpec {
            style,
            seed,
            ..DrumSpec::default()
        }
    }

    #[test]
    fn the_same_seed_writes_the_same_hits_and_another_seed_another() {
        let a = render_hits(&spec(DrumStyle::BrokenBeat, 7));
        assert_eq!(a, render_hits(&spec(DrumStyle::BrokenBeat, 7)));
        assert_ne!(a, render_hits(&spec(DrumStyle::BrokenBeat, 8)));
    }

    #[test]
    fn four_on_the_floor_keeps_a_kick_on_every_beat() {
        let hits = render_hits(&spec(DrumStyle::FourOnTheFloor, 3));
        for beat in 0..16 {
            assert!(
                hits.iter()
                    .any(|h| h.key == 36 && h.tick == beat * PPQ),
                "no kick on beat {beat}"
            );
        }
    }

    #[test]
    fn the_render_is_as_long_as_asked_and_stays_on_the_kit() {
        for bars in [1u32, 2, 4, 7, 16] {
            let s = DrumSpec {
                bars,
                kit: vec![36, 38, 42, 46],
                fill_every: 4,
                ..spec(DrumStyle::Straight, u32::from(bars as u8))
            };
            let hits = render_hits(&s);
            assert!(!hits.is_empty());
            let end = i64::from(bars) * 4 * PPQ;
            for h in &hits {
                assert!(h.tick >= 0 && h.tick + h.length <= end + PPQ, "{h:?}");
                assert!(s.kit.contains(&h.key), "{h:?}");
                assert!((1..=127).contains(&h.velocity));
            }
        }
    }

    #[test]
    fn a_fill_every_four_bars_adds_hits_to_the_last_bar() {
        let plain = DrumSpec {
            bars: 4,
            variation: 0.0,
            ..spec(DrumStyle::Straight, 5)
        };
        let filled = DrumSpec {
            fill_every: 4,
            fill_amount: 0.5,
            ..plain.clone()
        };
        let last = |hits: &[DrumHit]| {
            hits.iter()
                .filter(|h| h.tick >= 3 * 4 * PPQ + 2 * PPQ)
                .count()
        };
        assert_ne!(last(&render_hits(&plain)), last(&render_hits(&filled)));
    }

    #[test]
    fn swing_moves_the_odd_sixteenths_late() {
        let straight = render_hits(&spec(DrumStyle::FourOnTheFloor, 2));
        let swung = render_hits(&DrumSpec {
            swing: 40,
            ..spec(DrumStyle::FourOnTheFloor, 2)
        });
        assert!(straight.iter().all(|h| h.tick % 3_840 == 0));
        assert!(swung.iter().any(|h| h.tick % 3_840 != 0));
    }
}
