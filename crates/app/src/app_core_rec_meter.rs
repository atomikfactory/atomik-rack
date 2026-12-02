//! The Recording Meter window in the app core: the view, and what feeds it.
//!
//! The window shows the input of every armed audio track, large. The input is the one the
//! arrangement's track meters read (after the track's input gain), handed over by
//! `feed_track_meters` once per frame, so the window and the track headers always agree; a click
//! on a row clears the clip latch of the same track in its header.

use super::*;
use atomik_ui::{MeterSource, RecMeterInput, RecordingMeterView, TrackLevel};

impl<S: EngineSink> AppCore<S> {
    /// The Recording Meter window's view.
    pub fn recording_meter(&self) -> &RecordingMeterView {
        &self.rec_meter
    }

    /// The Recording Meter window's view, for the shell.
    pub fn recording_meter_mut(&mut self) -> &mut RecordingMeterView {
        &mut self.rec_meter
    }

    /// Hands the armed tracks' inputs of this frame to the window (`levels` are the track meters'
    /// readings, every audio track; only the ones that read their input are armed).
    pub(super) fn feed_recording_meter(&mut self, levels: &[TrackLevel], now_seconds: f64) {
        let inputs: Vec<RecMeterInput> = levels
            .iter()
            .filter(|l| l.source == MeterSource::Input)
            .map(|l| RecMeterInput {
                device: l.device.clone(),
                name: self
                    .doc()
                    .device(&l.device)
                    .map_or_else(|| l.device.0.clone(), |d| d.name.clone()),
                peaks: l.peaks,
                stereo: l.stereo,
            })
            .collect();
        self.rec_meter.feed(&inputs, now_seconds);
        // A click on a row cleared its latch: the track's header agrees.
        for device in self.rec_meter.take_clears() {
            self.arrangement
                .clear_meter_latch(&device, MeterSource::Input);
        }
    }
}
