//! Song files of other DAWs in the app core (File > Import Song from Another DAW).
//!
//! [`AppCore::import_project`] starts a worker ([`crate::project_import`]) that reads the file,
//! stores the recordings its clips play in the project's bundle and maps the arrangement; the UI
//! thread then registers the assets and adds everything in **one undo step**
//! (`WorkflowCommand::ImportProject`): the tracks go after the song's own, and the song's tempo
//! map, meter map and loop range become the file's. One message says what came in and what was
//! left out.

use super::AppCore;
use crate::audio_import::display_name;
use crate::project_import::{ImportedProject, spawn_project};
use crate::sink::EngineSink;
use atomik_model::{AssetMeta, Command, ProjectTrackContent, WorkflowCommand};
use std::path::{Path, PathBuf};

impl<S: EngineSink> AppCore<S> {
    /// Starts importing the song file at `path` (see the module docs).
    pub fn import_project(&mut self, path: PathBuf) {
        let bundle = match self.import_bundle() {
            Ok(b) => b,
            Err(e) => return self.reject(e),
        };
        let rate = self.doc().sample_rate;
        let rule = self.stream_rule();
        match spawn_project(
            self.audio.tx.clone(),
            self.audio.generation,
            bundle,
            rate,
            rule,
            path.clone(),
        ) {
            Ok(()) => {
                self.audio.pending += 1;
                self.report(format!("Importing {}\u{2026}", display_name(&path)));
            }
            Err(e) => self.reject(format!("project import: cannot start a worker: {e}")),
        }
    }

    /// Applies a finished song read: the assets are registered and the arrangement added in
    /// one undo step.
    pub(super) fn apply_project(&mut self, path: &Path, result: Result<ImportedProject, String>) {
        let file = display_name(path);
        let project = match result {
            Ok(p) => p,
            Err(e) => return self.reject(format!("{file}: {e}")),
        };
        for loaded in &project.loaded {
            self.insert_loaded(loaded);
            let Some(info) = &loaded.info else { continue };
            let registered = self.apply_command(Command::RegisterAsset {
                hash: info.hash.clone(),
                meta: AssetMeta {
                    channels: info.channels,
                    sample_rate: info.sample_rate,
                    frames: info.frames,
                    original_name: info.original_name.clone(),
                },
            });
            if registered.is_err() {
                // Already reported.
                return;
            }
        }
        let (mut notes, mut audio, mut note_clips, mut audio_clips) = (0, 0, 0, 0);
        for t in &project.import.tracks {
            match &t.content {
                ProjectTrackContent::Notes { clips, .. } => {
                    notes += 1;
                    note_clips += clips.len();
                }
                ProjectTrackContent::Audio { clips } => {
                    audio += 1;
                    audio_clips += clips.len();
                }
            }
        }
        let applied = self.apply_command(Command::Workflow(WorkflowCommand::ImportProject(
            project.import,
        )));
        if applied.is_err() {
            return;
        }
        self.after_view_change();
        let mut message = format!(
            "Imported {} from {}: {notes} instrument track(s) with {note_clips} note clip(s), \
             {audio} audio track(s) with {audio_clips} audio clip(s), the tempo, meter and loop",
            if notes + audio == 1 {
                "1 track"
            } else {
                "the tracks"
            },
            project.name
        );
        if !project.left_out.is_empty() {
            message.push_str(" \u{b7} not imported: ");
            message.push_str(&project.left_out.join("; "));
        }
        for line in &project.instruments {
            log::info!("{file}: {line}");
        }
        for line in &project.left_out {
            log::info!("{file}: not imported: {line}");
        }
        self.report(message);
    }
}
