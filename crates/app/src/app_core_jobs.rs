//! The background jobs the core runs, as one list: what the jobs lamp of the transport bar lights
//! for and lists in its tooltip.
//!
//! Every job already has its own state (a worker, a queue); this only reads them, once per frame,
//! and names the ones that run. Nothing here starts, stops or changes a job.

use super::*;

impl<S: EngineSink> AppCore<S> {
    /// The names of the jobs that run or wait in the background now (renders, analyses, scans,
    /// indexing, plugin renders), in a stable order; empty when nothing does.
    pub fn background_jobs(&self) -> Vec<&'static str> {
        let jobs = [
            (self.audio.pending > 0, "Loading audio files"),
            (self.saving() || self.collect_busy(), "Saving"),
            (self.backup_running(), "Backup"),
            (self.archive_busy(), "Archive"),
            (self.audio_export_busy(), "Export"),
            (self.stems_running(), "Stem separation"),
            (self.freeze_busy(), "Freeze and bounce renders"),
            (self.warp_busy(), "Time-stretch renders"),
            (
                !self.ara_calculating().is_empty(),
                "Plugin edit calculations",
            ),
            (self.browser_busy(), "Browser listing and indexing"),
            (self.plugin_scan_running(), "Plugin scan"),
            (self.video_busy(), "Video preparation"),
            (self.notes_busy(), "Note extraction"),
            (self.chords_busy(), "Chord and key analysis"),
            (self.energy_running(), "Energy analysis"),
            (self.masking_running(), "Masking analysis"),
            (self.mixcheck_running(), "Mix check"),
            (self.kick_bass_running(), "Kick and bass check"),
            (self.bass_read_running(), "Bass reading"),
            (self.delivery_running(), "Delivery measurement"),
            (self.sound_running(), "Sound analysis"),
            (self.tonal_job_running(), "Tonal learning"),
            (self.zone_busy(), "Decision zone analysis"),
        ];
        jobs.into_iter()
            .filter_map(|(running, name)| running.then_some(name))
            .collect()
    }
}
