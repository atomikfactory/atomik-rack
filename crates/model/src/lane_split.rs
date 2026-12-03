//! Splitting what a take played between two armed note lanes of a track, by a rule.
//!
//! With one lane armed, or none, a take is written to the lane as it was played; with several
//! armed, every armed lane gets the whole take. A [`LaneSplit`] changes that for a track with
//! exactly two armed lanes: the notes below the split point go to the lower armed lane, the notes
//! at or above it to the upper one, by key or by velocity. The rule is session state of the
//! arrangement (like which lanes are armed); nothing here is saved in a project.
//!
//! [`split_clip`] cuts a recorded clip in two with the rule: each half keeps the notes of its
//! side, and the expression curves of those notes; the controller lanes, program changes and
//! SysEx messages stay with the lower lane so they are not played twice.

use crate::song::{Clip, ClipContent, Note};
use std::sync::Arc;

/// What a split looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitBy {
    /// The key of the note.
    Key,
    /// The velocity of the note, as a MIDI value 1 to 127.
    Velocity,
}

/// A rule that sends the notes of a take to one of two armed lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneSplit {
    /// What the rule looks at.
    pub by: SplitBy,
    /// The first value (a key, or a velocity) that goes to the upper lane, 1 to 127.
    pub point: u8,
}

/// The key a new key split starts at (middle C).
pub const DEFAULT_KEY_POINT: u8 = 60;
/// The velocity a new velocity split starts at.
pub const DEFAULT_VELOCITY_POINT: u8 = 64;

impl LaneSplit {
    /// A split by `by` at its default point.
    pub fn new(by: SplitBy) -> Self {
        Self {
            by,
            point: match by {
                SplitBy::Key => DEFAULT_KEY_POINT,
                SplitBy::Velocity => DEFAULT_VELOCITY_POINT,
            },
        }
    }

    /// This split with its point moved by `delta` (kept within 1 to 127).
    #[must_use]
    pub fn stepped(self, delta: i16) -> Self {
        let point = (i16::from(self.point) + delta).clamp(1, 127);
        Self {
            point: u8::try_from(point).unwrap_or(self.point),
            ..self
        }
    }

    /// How much one step of the point moves it: a semitone for a key, 8 for a velocity.
    pub fn step(self) -> i16 {
        match self.by {
            SplitBy::Key => 1,
            SplitBy::Velocity => 8,
        }
    }

    /// Whether `note` goes to the upper lane.
    pub fn is_upper(self, note: &Note) -> bool {
        match self.by {
            SplitBy::Key => note.key >= self.point,
            SplitBy::Velocity => velocity_value(note.velocity) >= self.point,
        }
    }
}

/// A velocity in (0, 1] as the MIDI value 1 to 127 it was played with.
fn velocity_value(v: f32) -> u8 {
    (v * 127.0).round().clamp(1.0, 127.0) as u8
}

/// The part of the note clip `clip` that goes to the upper lane (`upper`) or to the lower one
/// under `split` (module docs). `None` when that side holds no note and carries nothing else, or
/// when `clip` is not a note clip. The clip keeps its place and length.
pub fn split_clip(clip: &Clip, split: LaneSplit, upper: bool) -> Option<Clip> {
    let ClipContent::Notes(notes) = &clip.content else {
        return None;
    };
    let kept: Vec<Note> = notes
        .iter()
        .filter(|n| split.is_upper(n) == upper)
        .copied()
        .collect();
    let mut out = clip.clone();
    // What is not tied to one note rides with the lower lane.
    if upper {
        out.controllers = Vec::new();
        out.param_lanes = Vec::new();
        let expression = clip
            .midi
            .expression
            .iter()
            .filter(|e| {
                kept.iter()
                    .any(|n| n.tick == e.tick && n.key == e.key && split.is_upper(n))
            })
            .cloned()
            .collect();
        let mut midi = crate::MidiData {
            expression,
            ..Default::default()
        };
        midi = midi.canonical();
        out.midi = Arc::new(midi);
    } else {
        let mut midi = (*clip.midi).clone();
        midi.expression.retain(|e| {
            kept.iter()
                .any(|n| n.tick == e.tick && n.key == e.key && !split.is_upper(n))
        });
        out.midi = Arc::new(midi.canonical());
    }
    let carries = !out.controllers.is_empty()
        || !out.param_lanes.is_empty()
        || out.midi.has_messages()
        || out.midi.tab.is_some();
    if kept.is_empty() && !carries {
        return None;
    }
    out.content = ClipContent::Notes(kept.into());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_split_sends_the_notes_at_or_above_the_point_up() {
        let s = LaneSplit::new(SplitBy::Key);
        assert!(!s.is_upper(&Note::new(0, 10, 59, 0.8)));
        assert!(s.is_upper(&Note::new(0, 10, 60, 0.8)));
    }

    #[test]
    fn a_velocity_split_reads_the_midi_velocity() {
        let s = LaneSplit::new(SplitBy::Velocity);
        assert!(!s.is_upper(&Note::new(0, 10, 60, 63.0 / 127.0)));
        assert!(s.is_upper(&Note::new(0, 10, 60, 64.0 / 127.0)));
    }

    #[test]
    fn the_point_steps_within_one_to_127() {
        let s = LaneSplit::new(SplitBy::Key);
        assert_eq!(s.stepped(1).point, 61);
        assert_eq!(s.stepped(-100).point, 1);
        assert_eq!(s.stepped(100).point, 127);
        assert_eq!(LaneSplit::new(SplitBy::Velocity).step(), 8);
    }

    fn clip(notes: Vec<Note>, expression: Vec<crate::NoteExpression>) -> Clip {
        Clip {
            id: crate::ClipId(1),
            start: 0,
            length: 15_360 * 4,
            offset: 0,
            loop_length: None,
            muted: false,
            name: None,
            color: None,
            scale: None,
            controllers: vec![crate::controller::ControllerLane::new(
                crate::controller::ControllerKind::PitchBend,
                Vec::new(),
            )],
            param_lanes: Vec::new(),
            midi: Arc::new(
                crate::MidiData {
                    expression,
                    ..Default::default()
                }
                .canonical(),
            ),
            groove: None,
            follow_song_key: true,
            pattern_offset: 0,
            grid: None,
            content: ClipContent::Notes(notes.into()),
        }
    }

    fn keys_of(c: &Clip) -> Vec<u8> {
        match &c.content {
            ClipContent::Notes(n) => n.iter().map(|n| n.key).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_clip_splits_into_its_two_sides_with_each_notes_expression() {
        let notes = vec![
            Note::new(0, 100, 48, 0.8),
            Note::new(200, 100, 72, 0.8),
            Note::new(400, 100, 50, 0.8),
        ];
        let bent = |tick, key| {
            let mut e = crate::NoteExpression::new(tick, key);
            e.pitch = vec![crate::ExpressionPoint::new(0, 1.0)];
            e
        };
        let expression = vec![bent(0, 48), bent(200, 72)];
        let c = clip(notes, expression);
        let s = LaneSplit::new(SplitBy::Key);
        let low = split_clip(&c, s, false).unwrap();
        let high = split_clip(&c, s, true).unwrap();
        assert_eq!(keys_of(&low), vec![48, 50]);
        assert_eq!(keys_of(&high), vec![72]);
        assert_eq!(low.midi.expression.len(), 1);
        assert_eq!(low.midi.expression[0].key, 48);
        assert_eq!(high.midi.expression.len(), 1);
        assert_eq!(high.midi.expression[0].key, 72);
        // The controllers ride with the lower lane only, and the clip keeps its place.
        assert_eq!(low.controllers.len(), 1);
        assert!(high.controllers.is_empty());
        assert_eq!((high.start, high.length), (c.start, c.length));
    }

    #[test]
    fn a_side_without_notes_is_none_unless_it_carries_controllers() {
        let c = clip(vec![Note::new(0, 100, 48, 0.8)], Vec::new());
        let s = LaneSplit::new(SplitBy::Key);
        assert!(split_clip(&c, s, true).is_none(), "nothing above the point");
        // The lower side holds the note and the controllers; with no note it still has them.
        let only_high = clip(vec![Note::new(0, 100, 80, 0.8)], Vec::new());
        let low = split_clip(&only_high, s, false).expect("the controllers stay below");
        assert!(keys_of(&low).is_empty());
        assert_eq!(low.controllers.len(), 1);
    }
}
