//! The musical context of a song, built from the song's own tempo map.
//!
//! The plug-in learns the song's tempo and meter through the content of the musical context:
//! tempo entries (a quarter note position at a time in seconds, linearly interpolated between
//! two entries) and bar signatures. [`TempoLookup`] is the small view of the song's tempo map this
//! crate needs, so it depends on neither the app nor the model; [`musical_context`] turns one
//! into a [`ContextSpec`].
//!
//! The interface says the plug-in interpolates linearly between entries, and the song's tempo
//! may ramp. Entries are therefore placed where the tempo map changes (every step and every start
//! and end of a ramp) and inside a ramp wherever a straight line between two entries would drift
//! from the map by more than a quarter of a frame; a constant tempo needs no more than its two
//! ends. With that, every bar line the plug-in derives from the entries lies within one frame of
//! the song's own frame for it.

use crate::graph::{BarPoint, ContextSpec, TempoPoint};

/// How far, in frames, a straight line between two entries may stray from the tempo map before
/// the stretch gets another entry.
const TOLERANCE_FRAMES: f64 = 0.25;
/// The deepest bisection of one stretch.
const MAX_DEPTH: u32 = 24;
/// No more entries than this are made, however long a ramp is.
const MAX_POINTS: usize = 50_000;

/// The song's tempo map as the host core needs it. Frames are song frames at the document's rate
/// (fractional where a position falls between two), quarters are quarter notes from the start of
/// the song. The map starts at the song's first frame, which is quarter 0.
pub trait TempoLookup {
    /// The position in quarter notes at a song frame.
    fn quarter_at(&self, frame: f64) -> f64;

    /// The song frame of a position in quarter notes: the inverse of [`TempoLookup::quarter_at`].
    fn frame_at(&self, quarter: f64) -> f64;

    /// The tempo in beats per minute at a song frame (inside a ramp, the tempo there).
    fn bpm_at(&self, frame: f64) -> f64;

    /// The frames where the map changes its rule: each step, and the start and the end of each
    /// ramp. Between two of them the map is smooth.
    fn knots(&self) -> Vec<f64>;

    /// The time signatures of the song, in quarter note order; the first one is where bar 1
    /// starts. Empty means 4/4 from the start.
    fn bars(&self) -> Vec<BarPoint>;
}

/// The musical context of a song: the tempo entries and bar signatures that describe `lookup`
/// from the first frame to `end_frame` (and, as the interface has the plug-in extend the last
/// stretch, beyond it at the tempo that ends the map).
///
/// `end_frame` is where the song's audio ends at the latest; the entries reach at least as far
/// as the last knot and one frame past it, so the final tempo is the map's final tempo.
pub fn musical_context(
    name: impl Into<String>,
    lookup: &dyn TempoLookup,
    end_frame: u64,
) -> ContextSpec {
    let mut anchors: Vec<i64> = vec![0];
    let mut last_knot = 0;
    for knot in lookup.knots() {
        if knot.is_finite() && knot > 0.0 {
            let frame = knot.round().min(i64::MAX as f64 / 2.0) as i64;
            last_knot = last_knot.max(frame);
            anchors.push(frame);
        }
    }
    let end = i64::try_from(end_frame)
        .unwrap_or(i64::MAX / 2)
        .max(last_knot.saturating_add(1))
        .max(1);
    anchors.push(end);
    anchors.sort_unstable();
    anchors.dedup();

    let point = |frame: i64| TempoPoint {
        frame,
        quarter: lookup.quarter_at(frame as f64),
    };
    let mut tempo = vec![point(anchors[0])];
    for pair in anchors.windows(2) {
        refine(lookup, point(pair[0]), point(pair[1]), 0, &mut tempo);
        tempo.push(point(pair[1]));
    }

    let mut bars = lookup.bars();
    bars.retain(|b| b.quarter.is_finite() && b.numerator > 0 && b.denominator > 0);
    bars.sort_by(|a, b| a.quarter.total_cmp(&b.quarter));
    if bars.is_empty() {
        bars.push(BarPoint {
            quarter: 0.0,
            numerator: 4,
            denominator: 4,
        });
    }
    ContextSpec {
        name: name.into(),
        tempo,
        bars,
    }
}

/// Adds entries strictly between `a` and `b` where the straight line between them strays from
/// the map by more than the tolerance at the middle (and so, in a smooth stretch, nearby).
fn refine(
    lookup: &dyn TempoLookup,
    a: TempoPoint,
    b: TempoPoint,
    depth: u32,
    out: &mut Vec<TempoPoint>,
) {
    if b.frame - a.frame < 2 || depth >= MAX_DEPTH || out.len() >= MAX_POINTS {
        return;
    }
    let mid = a.frame + (b.frame - a.frame) / 2;
    let on_map = TempoPoint {
        frame: mid,
        quarter: lookup.quarter_at(mid as f64),
    };
    // Where the straight line puts the middle, by time, against where the map has it.
    let t = (mid - a.frame) as f64 / (b.frame - a.frame) as f64;
    let line_quarter = a.quarter + (b.quarter - a.quarter) * t;
    if (lookup.frame_at(line_quarter) - mid as f64).abs() <= TOLERANCE_FRAMES {
        return;
    }
    refine(lookup, a, on_map, depth + 1, out);
    out.push(on_map);
    refine(lookup, on_map, b, depth + 1, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tempo map in code: constant, or with one step and one linear ramp, in the form the song
    /// has it (a ramp is linear in tempo over quarters).
    struct Map {
        rate: f64,
        /// (quarter, bpm, ramps to the next)
        events: Vec<(f64, f64, bool)>,
    }

    impl Map {
        /// Seconds at a quarter.
        fn seconds(&self, quarter: f64) -> f64 {
            let mut seconds = 0.0;
            for (i, &(q0, b0, ramp)) in self.events.iter().enumerate() {
                let q1 = self.events.get(i + 1).map_or(f64::INFINITY, |e| e.0);
                if quarter <= q0 {
                    break;
                }
                let upto = quarter.min(q1);
                let span = upto - q0;
                match (ramp, self.events.get(i + 1)) {
                    (true, Some(&(_, b1, _))) => {
                        let len = q1 - q0;
                        let b = b0 + (b1 - b0) * span / len;
                        seconds += 60.0 * len / (b1 - b0) * (b / b0).ln();
                    }
                    _ => seconds += span * 60.0 / b0,
                }
            }
            seconds
        }
    }

    impl TempoLookup for Map {
        fn quarter_at(&self, frame: f64) -> f64 {
            // Invert by bisection: the map is increasing.
            let seconds = frame / self.rate;
            let (mut lo, mut hi) = (0.0f64, 1.0e6f64);
            for _ in 0..200 {
                let mid = (lo + hi) / 2.0;
                if self.seconds(mid) < seconds {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (lo + hi) / 2.0
        }
        fn frame_at(&self, quarter: f64) -> f64 {
            self.seconds(quarter) * self.rate
        }
        fn bpm_at(&self, _frame: f64) -> f64 {
            120.0
        }
        fn knots(&self) -> Vec<f64> {
            self.events
                .iter()
                .skip(1)
                .map(|e| self.frame_at(e.0))
                .collect()
        }
        fn bars(&self) -> Vec<BarPoint> {
            Vec::new()
        }
    }

    #[test]
    fn a_constant_tempo_is_its_two_ends() {
        let map = Map {
            rate: 48_000.0,
            events: vec![(0.0, 120.0, false)],
        };
        let c = musical_context("Song", &map, 480_000);
        assert_eq!(c.tempo.len(), 2);
        assert_eq!((c.tempo[0].frame, c.tempo[1].frame), (0, 480_000));
        assert!(
            c.tempo[0].quarter.abs() < 1e-9,
            "the first entry is quarter 0"
        );
        assert_eq!(
            c.bars,
            vec![BarPoint {
                quarter: 0.0,
                numerator: 4,
                denominator: 4
            }],
            "no signature given means 4/4 from the start"
        );
    }

    #[test]
    fn a_step_is_a_knot_and_a_ramp_is_cut_until_a_line_follows_it_within_the_tolerance() {
        let map = Map {
            rate: 48_000.0,
            events: vec![
                (0.0, 100.0, false),
                (8.0, 100.0, true),
                (24.0, 200.0, false),
            ],
        };
        let c = musical_context("Song", &map, 2_000_000);
        // The step and the ramp's two ends are entries.
        for knot in map.knots() {
            assert!(
                c.tempo.iter().any(|p| p.frame == knot.round() as i64),
                "a knot at {knot}"
            );
        }
        // The ramp got more than its ends; the constant stretches did not.
        assert!(c.tempo.len() > 6, "{} entries", c.tempo.len());
        // Between any two entries the straight line follows the map within the tolerance.
        for pair in c.tempo.windows(2) {
            let mid = (pair[0].frame + pair[1].frame) / 2;
            let t = (mid - pair[0].frame) as f64 / (pair[1].frame - pair[0].frame) as f64;
            let q = pair[0].quarter + (pair[1].quarter - pair[0].quarter) * t;
            assert!(
                (map.frame_at(q) - mid as f64).abs() <= TOLERANCE_FRAMES + 1e-6,
                "between {} and {}",
                pair[0].frame,
                pair[1].frame
            );
        }
        assert!(c.tempo.windows(2).all(|p| p[0].frame < p[1].frame));
    }

    #[test]
    fn the_entries_reach_past_the_last_knot_and_the_bars_are_sorted_and_checked() {
        struct Odd(Map);
        impl TempoLookup for Odd {
            fn quarter_at(&self, f: f64) -> f64 {
                self.0.quarter_at(f)
            }
            fn frame_at(&self, q: f64) -> f64 {
                self.0.frame_at(q)
            }
            fn bpm_at(&self, f: f64) -> f64 {
                self.0.bpm_at(f)
            }
            fn knots(&self) -> Vec<f64> {
                vec![f64::NAN, -5.0, 96_000.0, 96_000.4]
            }
            fn bars(&self) -> Vec<BarPoint> {
                let bar = |quarter, numerator, denominator| BarPoint {
                    quarter,
                    numerator,
                    denominator,
                };
                vec![
                    bar(16.0, 3, 4),
                    bar(0.0, 4, 4),
                    bar(8.0, 0, 4),
                    bar(f64::NAN, 4, 4),
                ]
            }
        }
        let map = Odd(Map {
            rate: 48_000.0,
            events: vec![(0.0, 120.0, false)],
        });
        // The song is shorter than its last knot: the entries still pass it by one frame.
        let c = musical_context("Song", &map, 10);
        assert_eq!(c.tempo.last().unwrap().frame, 96_001);
        assert_eq!(
            c.bars.iter().map(|b| b.quarter).collect::<Vec<_>>(),
            [0.0, 16.0]
        );
    }
}
