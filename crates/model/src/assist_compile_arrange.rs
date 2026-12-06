//! The arrangement ops of the assistant's compiler: `copy_range`, `move_range`, `insert_bars`,
//! `delete_bars` and `duplicate_section`.
//!
//! No second editing engine: each op compiles to the commands the arrangement's own edits send.
//!
//! * `insert_bars` and `delete_bars` are `InsertTime` and `RemoveTime`, the Insert Bars and
//!   Remove Bars of the Edit menu: the whole arrangement moves (clips, take groups, markers,
//!   sections, tempo and meter changes, the loop and the song end). A clip that straddles the
//!   point is split there; one that straddles a removed range keeps both sides. A frozen track
//!   refuses both.
//! * `copy_range` is a copy of a time selection (`ClipSnapshot::capture_ranges`) and a paste
//!   (`PasteClips`) at the new bar. A clip that crosses an edge of the range contributes the
//!   part inside; the originals stay and what is already at the destination stays under the
//!   copy. Like the app's copy it carries clips only (automation clips included): not the chord
//!   lane, markers, sections or tempo and meter changes.
//! * `move_range` is the same copy, after the range is cut out of the clips (`CutOut`, the razor
//!   cut: a clip that crosses an edge is split there and the outside parts stay).
//! * `duplicate_section` is `copy_range` of a section's span, to the bar after it or to a bar,
//!   plus a section marker for the copy and the chords of the chord lane inside the span (cut to
//!   it, shifted, written into the gaps of the destination like `write_chords` in `merge` mode).
//!   Only this op carries chords: `copy_range` and `move_range` stay clips only.

use super::{Cx, MAX_BAR, MAX_CLIP_BARS, R, clean_name, model};
use crate::harmony::ChordEvent;
use crate::song::MAX_MARKER_NAME;
use crate::{ClipId, ClipSnapshot, Command, DeviceKey, RangeMarker, SongCommand, WorkflowCommand};

/// The lanes (track and lane index) an arrangement op reads.
type Lanes = Vec<(DeviceKey, usize)>;

impl Cx<'_, '_> {
    /// The tick range of bars `from..=to`.
    fn bars_span(&self, from: u32, to: u32) -> R<(i64, i64)> {
        if to < from {
            return Err(format!(
                "the range ends at bar {to}, before it starts at bar {from}"
            ));
        }
        let start = self.bar_start(from)?;
        if to > MAX_BAR {
            return Err(format!("bar {to} is outside 1..={MAX_BAR}"));
        }
        let end = self.bar_start(to + 1)?;
        Ok((start, end))
    }

    /// Every lane of the named tracks (every track when none is named).
    fn range_lanes(&self, tracks: &[String]) -> R<Lanes> {
        let keys: Vec<DeviceKey> = if tracks.is_empty() {
            self.rack()
                .song
                .tracks
                .iter()
                .map(|t| t.device.clone())
                .collect()
        } else {
            let mut keys = Vec::new();
            for text in tracks {
                let key = self.track(text)?;
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
            keys
        };
        let mut lanes = Vec::new();
        for key in keys {
            if let Some(t) = self.rack().song.track(&key) {
                lanes.extend((0..t.lanes.len()).map(|l| (key.clone(), l)));
            }
        }
        Ok(lanes)
    }

    /// The clips of `lanes` that touch `[start, end)`.
    fn clips_in(&self, lanes: &Lanes, (start, end): (i64, i64)) -> Vec<ClipId> {
        let mut ids = Vec::new();
        for (key, lane) in lanes {
            if let Some(l) = self.rack().song.track(key).and_then(|t| t.lanes.get(*lane)) {
                ids.extend(
                    l.clips
                        .iter()
                        .filter(|c| c.end() > start && c.start < end)
                        .map(|c| c.id),
                );
            }
        }
        ids
    }

    /// Pastes a snapshot at `at` and touches the clips it made.
    fn paste_at(&mut self, snapshot: ClipSnapshot, at: i64) -> R<()> {
        let first = self.rack().song.next_clip_id;
        for e in &snapshot.entries {
            self.touch_track(&e.device);
        }
        self.apply(Command::Workflow(WorkflowCommand::PasteClips {
            track: None,
            lane: None,
            at_tick: at,
            clips: snapshot,
        }))?;
        let after = self.rack().song.next_clip_id;
        for id in first..after {
            self.touch_clip(ClipId(id));
        }
        Ok(())
    }

    fn nothing_in(from: u32, to: u32, verb: &str) -> String {
        format!("no clip plays in bars {from}-{to} on those tracks: there is nothing to {verb}")
    }

    pub(super) fn copy_range(
        &mut self,
        from_bar: u32,
        to_bar: u32,
        at_bar: u32,
        tracks: &[String],
    ) -> R<()> {
        let range = self.bars_span(from_bar, to_bar)?;
        let at = self.bar_start(at_bar)?;
        let lanes = self.range_lanes(tracks)?;
        if self.clips_in(&lanes, range).is_empty() {
            return Err(Self::nothing_in(from_bar, to_bar, "copy"));
        }
        let snapshot = ClipSnapshot::capture_ranges(self.rack(), &lanes, range).map_err(model)?;
        self.paste_at(snapshot, at)
    }

    pub(super) fn move_range(
        &mut self,
        from_bar: u32,
        to_bar: u32,
        at_bar: u32,
        tracks: &[String],
    ) -> R<()> {
        let range = self.bars_span(from_bar, to_bar)?;
        let at = self.bar_start(at_bar)?;
        if at == range.0 {
            return Err(format!("the range already starts at bar {at_bar}"));
        }
        let lanes = self.range_lanes(tracks)?;
        let ids = self.clips_in(&lanes, range);
        if ids.is_empty() {
            return Err(Self::nothing_in(from_bar, to_bar, "move"));
        }
        let snapshot = ClipSnapshot::capture_ranges(self.rack(), &lanes, range).map_err(model)?;
        for id in &ids {
            self.touch_clip(*id);
        }
        self.apply(Command::Workflow(WorkflowCommand::CutOut {
            ids,
            start: range.0,
            end: range.1,
            copy: false,
        }))?;
        self.paste_at(snapshot, at)
    }

    pub(super) fn insert_bars(&mut self, at_bar: u32, count: u32) -> R<()> {
        if count == 0 || count > MAX_CLIP_BARS {
            return Err(format!("count must be 1..={MAX_CLIP_BARS} bars"));
        }
        let at = self.bar_start(at_bar)?;
        let end = self
            .rack()
            .song
            .meter_table()
            .map()
            .bar_start(at_bar.saturating_add(count));
        self.apply(Command::Workflow(WorkflowCommand::InsertTime {
            at,
            length: end - at,
        }))?;
        self.touch_all_tracks();
        Ok(())
    }

    pub(super) fn delete_bars(&mut self, from_bar: u32, to_bar: u32) -> R<()> {
        let (at, end) = self.bars_span(from_bar, to_bar)?;
        self.apply(Command::Workflow(WorkflowCommand::RemoveTime {
            at,
            length: end - at,
        }))?;
        self.touch_all_tracks();
        Ok(())
    }

    fn touch_all_tracks(&mut self) {
        let keys: Vec<DeviceKey> = self
            .rack()
            .song
            .tracks
            .iter()
            .map(|t| t.device.clone())
            .collect();
        for k in keys {
            self.touch_track(&k);
        }
    }

    pub(super) fn duplicate_section(
        &mut self,
        section: &str,
        at_bar: Option<u32>,
        name: Option<&str>,
        tracks: &[String],
    ) -> R<()> {
        let id = self
            .env
            .aliases
            .section(section)
            .map_err(|e| e.to_string())?;
        let found = self
            .rack()
            .song
            .ranges
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or_else(|| format!("`{section}` is not a section of the song now"))?;
        let at = match at_bar {
            Some(bar) => self.bar_start(bar)?,
            None => found.end,
        };
        let length = found.end - found.start;
        let copy_name = match name {
            Some(n) => clean_name("section", n, MAX_MARKER_NAME)?,
            None => {
                let mut n = format!("{} 2", found.name);
                while n.chars().count() > MAX_MARKER_NAME {
                    n.pop();
                }
                n
            }
        };
        let lanes = self.range_lanes(tracks)?;
        let range = (found.start, found.end);
        if !self.clips_in(&lanes, range).is_empty() {
            let snapshot =
                ClipSnapshot::capture_ranges(self.rack(), &lanes, range).map_err(model)?;
            self.paste_at(snapshot, at)?;
        }
        let shift = at - found.start;
        let chords: Vec<ChordEvent> = self
            .rack()
            .song
            .harmony
            .chords
            .iter()
            .filter(|c| c.end() > found.start && c.tick < found.end)
            .map(|c| {
                let tick = c.tick.max(found.start);
                let end = c.end().min(found.end);
                ChordEvent {
                    tick: tick + shift,
                    length: end - tick,
                    ..*c
                }
            })
            .collect();
        if !chords.is_empty() {
            let harmony =
                self.rack()
                    .song
                    .harmony
                    .with_chords_in_range((at, at + length), &chords, true)?;
            self.apply(Command::Song(SongCommand::SetHarmony(harmony)))?;
        }
        let song = &self.rack().song;
        let mut ranges = song.ranges.clone();
        ranges.push(RangeMarker {
            id: song.next_range_id(),
            start: at,
            end: at + length,
            name: copy_name,
            color: None,
        });
        ranges.sort_by_key(|r| (r.start, r.id));
        self.apply(Command::Song(SongCommand::SetRanges(ranges)))
    }
}
