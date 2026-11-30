//! The model of the test plug-in and its pure reference.
//!
//! A modification holds a list of edits in source frames. Output for source frame `n` is the
//! source sample times the gains of the edits that cover `n`, negated when an odd number of them
//! flip. [`reference`] is the pure twin the tests compare the plug-in's render with, bit for bit.

/// Unity gain in Q15.
pub const UNITY_Q15: u32 = 32_768;

/// One edit of a modification: a gain and an optional inversion over a span of source frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edit {
    /// First source frame covered.
    pub start: u64,
    /// One past the last source frame covered.
    pub end: u64,
    /// Gain as a Q15 fixed point number: 32 768 is unity.
    pub gain_q15: u32,
    /// The edit inverts the signal.
    pub flip: bool,
}

impl Edit {
    /// The edit covers `frame`.
    pub fn covers(&self, frame: u64) -> bool {
        frame >= self.start && frame < self.end
    }

    /// The edit changes nothing.
    pub fn is_identity(&self) -> bool {
        self.gain_q15 == UNITY_Q15 && !self.flip
    }

    /// The gain as a float; exact for every Q15 value.
    #[allow(clippy::cast_precision_loss)]
    pub fn gain(&self) -> f32 {
        self.gain_q15 as f32 / UNITY_Q15 as f32
    }
}

/// The edited sample for source frame `frame`.
pub fn apply_sample(edits: &[Edit], frame: u64, sample: f32) -> f32 {
    let mut gain = 1.0f32;
    let mut flips = false;
    let mut any = false;
    for e in edits.iter().filter(|e| e.covers(frame)) {
        gain *= e.gain();
        flips ^= e.flip;
        any = true;
    }
    if !any {
        return sample;
    }
    let v = sample * gain;
    if flips { -v } else { v }
}

/// The edited signal of one channel: `source` with the edits applied. With no edits it is the
/// source itself, bit for bit.
pub fn reference(edits: &[Edit], source: &[f32]) -> Vec<f32> {
    source
        .iter()
        .enumerate()
        .map(|(n, &s)| apply_sample(edits, n as u64, s))
        .collect()
}

/// The edited signal of every channel.
pub fn reference_planar(edits: &[Edit], source: &[Vec<f32>]) -> Vec<Vec<f32>> {
    source.iter().map(|c| reference(edits, c)).collect()
}

/// The modification leaves the signal of its source as it is.
pub fn preserves_signal(edits: &[Edit]) -> bool {
    edits.iter().all(Edit::is_identity)
}

/// Frames of a time in seconds at a rate, rounded to the nearest frame.
#[allow(clippy::cast_possible_truncation)]
pub fn frames_of(seconds: f64, rate: f64) -> i64 {
    (seconds * rate).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(start: u64, end: u64, gain_q15: u32, flip: bool) -> Edit {
        Edit {
            start,
            end,
            gain_q15,
            flip,
        }
    }

    #[test]
    fn no_edits_return_the_source_bit_for_bit() {
        let src = [0.5f32, -0.25, f32::MIN_POSITIVE, -0.0, 1.0e-30];
        let out = reference(&[], &src);
        for (a, b) in out.iter().zip(&src) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
        assert!(preserves_signal(&[]));
    }

    #[test]
    fn an_edit_scales_and_flips_only_the_frames_it_covers() {
        let src = [1.0f32; 8];
        let out = reference(
            &[
                edit(2, 4, UNITY_Q15 / 2, false),
                edit(3, 6, UNITY_Q15, true),
            ],
            &src,
        );
        assert_eq!(out, [1.0, 1.0, 0.5, -0.5, -1.0, -1.0, 1.0, 1.0]);
    }

    #[test]
    fn two_flips_cancel_and_gains_multiply() {
        let src = [0.5f32; 3];
        let edits = [
            edit(0, 3, UNITY_Q15 / 2, true),
            edit(1, 2, UNITY_Q15 / 2, true),
        ];
        assert_eq!(reference(&edits, &src), [-0.25, 0.125, -0.25]);
    }

    #[test]
    fn identity_edits_preserve_the_signal_and_others_do_not() {
        assert!(preserves_signal(&[edit(0, 10, UNITY_Q15, false)]));
        assert!(!preserves_signal(&[edit(0, 10, UNITY_Q15 - 1, false)]));
        assert!(!preserves_signal(&[edit(0, 10, UNITY_Q15, true)]));
    }

    #[test]
    fn seconds_round_to_the_nearest_frame() {
        assert_eq!(frames_of(1.0, 48_000.0), 48_000);
        assert_eq!(frames_of(0.4 / 48_000.0, 48_000.0), 0);
        assert_eq!(frames_of(1.6 / 48_000.0, 48_000.0), 2);
    }
}
