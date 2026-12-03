//! Dub and Alt: a new overdub layer on the fly.
//!
//! Dub adds a lane to every armed track and makes it the lane the next pass records to; with a
//! take running, the take so far is written to the lane it began on (as a locate does) and a new
//! take starts on the new lane at once, so what is played before the key press and after it each
//! land on their own layer. Alt does the same and also mutes the lane the last pass went to, so
//! the new layer replaces it. Each press is one undo step.
//!
//! The same holds for an armed audio track, whose lanes play together (an audio lane is added,
//! and the old ones keep playing after a Dub): a pass is written to the lane that is picked when
//! the take starts, so a take that is still being written when the next Dub is pressed lands on
//! the lane it began on. Takes and comping work inside each lane. Frozen tracks and tracks at
//! the lane limit are skipped.

use super::*;
use atomik_model::MAX_NOTE_LANES;

impl<S: EngineSink> AppCore<S> {
    /// The armed tracks a dub adds a lane to, each with the lane its last pass went to.
    fn dub_targets(&self) -> Vec<(DeviceKey, usize)> {
        self.doc()
            .song
            .tracks
            .iter()
            .filter(|t| t.armed && !t.is_automation_only() && t.frozen.is_none())
            .filter(|t| t.stack_lane_count() < MAX_NOTE_LANES)
            .map(|t| (t.device.clone(), self.arrangement.record_lane(&t.device)))
            .collect()
    }

    /// Dub (`alt` false) or Alt (`alt` true): see the module docs.
    pub(super) fn dub(&mut self, alt: bool) {
        let targets = self.dub_targets();
        if targets.is_empty() {
            self.reject(
                "Dub needs an armed note or audio track that is not frozen and has room for another lane"
                    .to_string(),
            );
            return;
        }
        // The take so far goes to the lane it began on, then a new one starts.
        let was_recording = self.take.is_some();
        if was_recording {
            let state = self.sink.transport_state();
            self.finish_take(&state);
        }
        let mut commands = Vec::new();
        for (device, lane) in &targets {
            commands.push(Command::Song(SongCommand::AddNoteLane {
                device: device.clone(),
                name: None,
            }));
            let muted = self
                .doc()
                .song
                .track(device)
                .and_then(|t| t.lanes.get(*lane))
                .is_some_and(|l| l.muted);
            if alt && !muted {
                commands.push(Command::Song(SongCommand::SetLaneMuted {
                    device: device.clone(),
                    lane: *lane,
                    muted: true,
                }));
            }
        }
        // One undo step: the first command opens it, the others join it.
        for (i, command) in commands.into_iter().enumerate() {
            self.join_next = i > 0;
            let applied = self.apply_command(command).is_ok();
            self.join_next = false;
            if !applied {
                break;
            }
        }
        self.after_view_change();
        for (device, _) in &targets {
            let new = self
                .doc()
                .song
                .track(device)
                .map_or(0, |t| t.stack_lane_count().saturating_sub(1));
            self.arrangement.set_selected_lane(device, new);
        }
        if was_recording {
            self.start_recording();
        }
    }

    /// Writes the passes `laps` of a loop recording (Alt Lanes record mode) to a new note lane
    /// each, after the track's last note lane, with the lanes of all but the last pass muted, as
    /// one undo step; the last lane becomes the selected one. False, with nothing written and the
    /// reason reported, when the track has no room for that many lanes (the passes are then
    /// written as takes).
    pub(super) fn write_alt_lane_passes(
        &mut self,
        device: &DeviceKey,
        laps: &[atomik_model::Clip],
    ) -> bool {
        let Some(count) = self.doc().song.track(device).map(|t| t.note_lane_count()) else {
            return false;
        };
        if count + laps.len() > MAX_NOTE_LANES {
            self.reject(
                "not enough free note lanes for every pass: the passes were kept as takes"
                    .to_string(),
            );
            return false;
        }
        let mut commands = Vec::new();
        for (i, clip) in laps.iter().enumerate() {
            commands.push(Command::Song(SongCommand::AddNoteLane {
                device: device.clone(),
                name: None,
            }));
            commands.push(Command::Song(SongCommand::AddClip {
                device: device.clone(),
                lane: count + i,
                clip: clip.clone(),
            }));
            if i + 1 < laps.len() {
                commands.push(Command::Song(SongCommand::SetLaneMuted {
                    device: device.clone(),
                    lane: count + i,
                    muted: true,
                }));
            }
        }
        for (i, command) in commands.into_iter().enumerate() {
            self.join_next = i > 0;
            let applied = self.apply_command(command).is_ok();
            self.join_next = false;
            if !applied {
                break;
            }
        }
        self.arrangement
            .set_selected_lane(device, count + laps.len() - 1);
        true
    }
}
