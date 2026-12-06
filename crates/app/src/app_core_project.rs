//! Song files of other DAWs in the app core (File > Import Song from Another DAW).
//!
//! [`AppCore::import_project`] starts a worker ([`crate::project_import`]) that reads the file
//! into a plan; the **import dialog** then shows it ([`AppCore::project_dialog`]): every track
//! that holds clips with a box to bring it in, the Atomik instrument a track that plays notes
//! gets (the closest one, changed with the arrows), and a box for the song's tempo, meter and
//! loop. **Import** starts a second worker that stores the recordings the chosen audio clips play
//! in the project's bundle and maps the choices; the UI thread then registers the assets and adds
//! everything in **one undo step** (`WorkflowCommand::ImportProject`). One message says what came
//! in and what was left out.

use super::AppCore;
use crate::audio_import::display_name;
use crate::project_import::{
    INSTRUMENT_CHOICES, ImportedProject, PlanPlugin, ProjectPlan, spawn_plan, spawn_project,
};
use crate::sink::EngineSink;
use atomik_device_sdk::{PluginFormat, PluginKindHint};
use atomik_interchange::reason;
use atomik_model::{AssetMeta, Command, ProjectTrackContent, WorkflowCommand};
use atomik_plugin_host::PluginStatus;
use atomik_ui::{ProjectDialogChoice, ProjectDialogState, ProjectDialogTrack};
use std::path::{Path, PathBuf};

/// The state blob the VST3 host keeps for a plugin device: `AVS1`, then the component state and
/// the controller state, each as a little-endian `u32` length and its bytes (the layout of
/// `atomik-plugin-vst3`'s state packing, which the tests check this against).
pub(crate) fn vst3_state(
    component: &[u8],
    controller: &[u8],
) -> atomik_device_sdk::PluginStateBlob {
    let mut out = Vec::with_capacity(12 + component.len() + controller.len());
    out.extend_from_slice(b"AVS1");
    for section in [component, controller] {
        out.extend_from_slice(&(section.len() as u32).to_le_bytes());
        out.extend_from_slice(section);
    }
    atomik_device_sdk::PluginStateBlob(out)
}

impl<S: EngineSink> AppCore<S> {
    /// Starts reading the song file at `path`; the import dialog opens when it is read.
    pub fn import_project(&mut self, path: PathBuf) {
        match spawn_plan(self.audio.tx.clone(), self.audio.generation, path.clone()) {
            Ok(()) => {
                self.audio.pending += 1;
                self.report(format!("Reading {}\u{2026}", display_name(&path)));
            }
            Err(e) => self.reject(format!("song import: cannot start a worker: {e}")),
        }
    }

    /// A song was read: the import dialog shows it.
    pub(super) fn apply_project_plan(&mut self, path: &Path, result: Result<ProjectPlan, String>) {
        match result {
            Ok(plan) if plan.tracks.is_empty() => self.reject(format!(
                "{}: the song has no clips to import",
                display_name(path)
            )),
            Ok(mut plan) => {
                self.match_plugins(&mut plan);
                self.project_plan = Some(plan);
            }
            Err(e) => self.reject(format!("{}: {e}", display_name(path))),
        }
    }

    /// Gives each track whose device is a plugin the same plugin when it is installed (the
    /// VST3 by its class id, with the state the song saved; another plugin by its name), and
    /// notes the ones that are not.
    fn match_plugins(&self, plan: &mut ProjectPlan) {
        let mut missing = Vec::new();
        for i in 0..plan.tracks.len() {
            let t = &plan.tracks[i];
            if t.audio {
                continue;
            }
            let Some(device) = plan
                .song
                .tracks
                .get(t.index)
                .and_then(|st| plan.song.device(st.device))
                .filter(|d| d.is_plugin())
                .cloned()
            else {
                continue;
            };
            match self.installed_plugin(&device) {
                Some(p) => {
                    let t = &mut plan.tracks[i];
                    t.instrument = p.type_id();
                    t.plugin = Some(p);
                }
                None => missing.push(device.display_type().to_owned()),
            }
        }
        if !missing.is_empty() {
            missing.sort();
            missing.dedup();
            plan.left_out.insert(
                0,
                format!(
                    "plugin(s) that are not installed, played by a built-in instrument: {}",
                    missing.join(", ")
                ),
            );
        }
    }

    /// The installed instrument plugin that is `device`'s plugin.
    fn installed_plugin(&self, device: &reason::Device) -> Option<PlanPlugin> {
        let usable = |e: &&atomik_plugin_host::PluginEntry| {
            e.status == PluginStatus::Ok && e.kind == PluginKindHint::Instrument
        };
        let entries = self.plugin_catalog().entries();
        let class = device.vst3_class();
        let by_class = class.as_ref().and_then(|c| {
            entries.iter().filter(usable).find(|e| {
                e.plugin.format == PluginFormat::Vst3 && e.plugin.id.eq_ignore_ascii_case(c)
            })
        });
        let entry = by_class.or_else(|| {
            let name = device.display_type();
            entries
                .iter()
                .filter(usable)
                .find(|e| e.name.trim().eq_ignore_ascii_case(name.trim()))
        })?;
        // The saved state carries over only to the very same VST3 plugin.
        let state = match (&class, &device.vst3_preset) {
            (Some(c), Some(bytes))
                if entry.plugin.format == PluginFormat::Vst3
                    && entry.plugin.id.eq_ignore_ascii_case(c) =>
            {
                atomik_interchange::vstpreset::sections(bytes, c)
                    .ok()
                    .map(|(component, controller)| vst3_state(&component, &controller))
            }
            _ => None,
        };
        Some(PlanPlugin {
            plugin: entry.plugin.clone(),
            name: entry.name.clone(),
            layout: (*entry.layout).clone(),
            path_hint: Some(entry.path.display().to_string()),
            state,
        })
    }

    /// The instruments the dialog offers, those the registry holds.
    fn project_instruments(&self) -> Vec<&'static str> {
        INSTRUMENT_CHOICES
            .into_iter()
            .filter(|id| self.registry().descriptor(id).is_some())
            .collect()
    }

    /// The name of instrument `id` as the rack shows it.
    fn instrument_name(&self, id: &str) -> String {
        self.registry()
            .descriptor(id)
            .map_or_else(|| id.to_owned(), |d| d.name.to_owned())
    }

    /// What the import dialog shows, while it is open.
    pub fn project_dialog(&self) -> Option<ProjectDialogState> {
        let plan = self.project_plan.as_ref()?;
        Some(ProjectDialogState {
            file: plan.name.clone(),
            tracks: plan
                .tracks
                .iter()
                .map(|t| ProjectDialogTrack {
                    name: t.name.clone(),
                    source: t.source.clone(),
                    clips: t.clips,
                    audio: t.audio,
                    include: t.include,
                    instrument: if t.audio {
                        String::new()
                    } else if let Some(p) =
                        t.plugin.as_ref().filter(|p| p.type_id() == t.instrument)
                    {
                        p.name.clone()
                    } else {
                        self.instrument_name(&t.instrument)
                    },
                })
                .collect(),
            song_settings: plan.song_settings,
            left_out: plan.left_out.clone(),
        })
    }

    /// A box, arrow or button of the import dialog.
    pub fn project_dialog_choice(&mut self, choice: ProjectDialogChoice) {
        let choices = self.project_instruments();
        let Some(plan) = self.project_plan.as_mut() else {
            return;
        };
        match choice {
            ProjectDialogChoice::ToggleTrack(i) => {
                if let Some(t) = plan.tracks.get_mut(i) {
                    t.include = !t.include;
                }
            }
            ProjectDialogChoice::PrevInstrument(i) | ProjectDialogChoice::NextInstrument(i) => {
                if let Some(t) = plan.tracks.get_mut(i).filter(|t| !t.audio)
                    && !choices.is_empty()
                {
                    // The matched plugin first, then the built-in instruments.
                    let mut choices: Vec<String> =
                        choices.iter().map(|c| (*c).to_owned()).collect();
                    if let Some(p) = &t.plugin {
                        choices.insert(0, p.type_id());
                    }
                    let at = choices.iter().position(|c| *c == t.instrument);
                    let n = choices.len();
                    let next = match (choice, at) {
                        (ProjectDialogChoice::NextInstrument(_), Some(a)) => (a + 1) % n,
                        (_, Some(a)) => (a + n - 1) % n,
                        (_, None) => 0,
                    };
                    t.instrument = choices[next].clone();
                    // Stepping a track brings it in.
                    t.include = true;
                }
            }
            ProjectDialogChoice::ToggleSongSettings => plan.song_settings = !plan.song_settings,
            ProjectDialogChoice::Cancel => self.project_plan = None,
            ProjectDialogChoice::Import => {
                if let Some(plan) = self.project_plan.take() {
                    self.start_project_import(plan);
                }
            }
        }
    }

    fn start_project_import(&mut self, plan: ProjectPlan) {
        if !plan.tracks.iter().any(|t| t.include) && !plan.song_settings {
            return self.report("Nothing was chosen to import".to_owned());
        }
        let bundle = match self.import_bundle() {
            Ok(b) => b,
            Err(e) => return self.reject(e),
        };
        let rate = self.doc().sample_rate;
        let rule = self.stream_rule();
        let name = plan.name.clone();
        match spawn_project(
            self.audio.tx.clone(),
            self.audio.generation,
            bundle,
            rate,
            rule,
            plan,
        ) {
            Ok(()) => {
                self.audio.pending += 1;
                self.report(format!("Importing {name}\u{2026}"));
            }
            Err(e) => self.reject(format!("song import: cannot start a worker: {e}")),
        }
    }

    /// Applies a finished song import: the assets are registered and the arrangement added in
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
        let song_settings = project.import.tempo.is_some();
        let applied = self.apply_command(Command::Workflow(WorkflowCommand::ImportProject(
            project.import,
        )));
        if applied.is_err() {
            return;
        }
        self.after_view_change();
        let mut message = format!(
            "Imported from {}: {notes} instrument track(s) with {note_clips} note clip(s), \
             {audio} audio track(s) with {audio_clips} audio clip(s){}",
            project.name,
            if song_settings {
                ", the tempo, meter and loop"
            } else {
                ""
            }
        );
        if !project.left_out.is_empty() {
            message.push_str(" \u{b7} not imported: ");
            message.push_str(&project.left_out.join("; "));
        }
        for line in &project.left_out {
            log::info!("{file}: not imported: {line}");
        }
        self.report(message);
    }
}
