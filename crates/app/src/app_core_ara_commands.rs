//! The ARA commands of the menus: Edit with ARA Plugin, Open ARA Editor, the two ways of
//! detaching an edit, Make Unique and Reload.
//!
//! They work on the selected clips and say why when they cannot: the model's own words for what
//! it refuses, the app's for what only it knows (no plugin installed, nothing selected, a render
//! still being calculated). The list the Edit with ARA Plugin menu shows is the catalogue's
//! usable VST3 plugins that have an ARA side, without the ones the user disabled or that are
//! quarantined, sorted by name like the browser's lists; the command's argument is the place in
//! that list.

use super::*;
use atomik_model::ClipContent;
use atomik_model::ara::AraSessionInfo;

impl<S: EngineSink> AppCore<S> {
    /// The installed ARA plugins the Edit with ARA Plugin menu offers, with their names, sorted by
    /// name (ignoring case). Empty while plugins are off.
    pub fn ara_plugin_list(&self) -> Vec<(PluginRef, String)> {
        let p = &self.plugins;
        if !p.settings.enabled {
            return Vec::new();
        }
        let mut list: Vec<(PluginRef, String)> = p
            .host
            .catalog()
            .entries()
            .iter()
            .filter(|e| {
                let id = e.plugin.type_id();
                e.status == atomik_plugin_host::PluginStatus::Ok
                    && e.plugin.format == PluginFormat::Vst3
                    && e.ara.is_some()
                    && !p.user.is_quarantined(&id)
                    && !p.user.is_disabled(&id)
            })
            .map(|e| (e.plugin.clone(), e.name.clone()))
            .collect();
        list.sort_by_cached_key(|(plugin, name)| (name.to_lowercase(), plugin.id.clone()));
        list
    }

    /// The selected audio clips that have an ARA edit, in song order, with the edit of each.
    fn ara_selected_clips(&self) -> Vec<(ClipId, AraEditId)> {
        let song = &self.doc().song;
        let mut out: Vec<(i64, ClipId, AraEditId)> = self
            .arrangement
            .selected_clips()
            .into_iter()
            .filter_map(|id| {
                let (_, _, clip) = song.clip(id)?;
                match &clip.content {
                    ClipContent::Audio(a) => a.ara.map(|edit| (clip.start, id, edit)),
                    _ => None,
                }
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, id, edit)| (id, edit)).collect()
    }

    /// Edit with ARA Plugin: gives the selected audio clips an edit made by the plugin at place
    /// `index` of [`AppCore::ara_plugin_list`] (clips that share a file share the edit) and opens
    /// the plugin's editor with them selected. Clips the plugin already edits are left as they
    /// are; when all are, only the editor opens. False when nothing was done; the user was told
    /// why.
    pub fn ara_edit_with(&mut self, index: usize) -> bool {
        self.ara_edit_with_expected(index, None)
    }

    /// [`AppCore::ara_edit_with`] for a menu row that was built from an earlier list: `expected`
    /// is the plugin the row named. When the list changed since and place `index` now holds
    /// another plugin, nothing is done and the user is told, never the other plugin is used.
    pub fn ara_edit_with_expected(&mut self, index: usize, expected: Option<&PluginRef>) -> bool {
        let list = self.ara_plugin_list();
        if list.is_empty() {
            self.reject("No ARA plugin is installed".to_string());
            return false;
        }
        let Some((plugin, _)) = list.get(index).cloned() else {
            self.reject("That ARA plugin is not in the list".to_string());
            return false;
        };
        if expected.is_some_and(|e| *e != plugin) {
            self.reject("The list of ARA plugins changed: choose the plugin again".to_string());
            return false;
        }
        let clips: Vec<ClipId> = self.selected_audio().iter().map(|s| s.id).collect();
        let Some(first) = clips.first().copied() else {
            self.reject("Select an audio clip to edit with an ARA plugin".to_string());
            return false;
        };
        let edits = &self.doc().ara.edits;
        let done = clips.iter().all(|c| {
            self.doc()
                .song
                .clip(*c)
                .and_then(|(_, _, clip)| match &clip.content {
                    ClipContent::Audio(a) => a.ara,
                    _ => None,
                })
                .and_then(|e| edits.get(&e))
                .is_some_and(|e| e.plugin == plugin)
        });
        if !done {
            let Some(info) = self
                .plugins
                .host
                .catalog()
                .entry(&plugin)
                .and_then(|e| e.ara.as_deref())
                .map(session_info)
            else {
                self.reject("That ARA plugin is not installed".to_string());
                return false;
            };
            let attach = AraCommand::Attach {
                clips,
                plugin,
                info,
            };
            if self.apply_command(Command::Ara(attach)).is_err() {
                return false;
            }
        }
        self.ara_open_editor(AraEditorTarget::Clip(first))
    }

    /// Open ARA Editor: the editor of the edit the first selected ARA clip points at, with the
    /// selection shown there.
    pub fn ara_open_selected(&mut self) -> bool {
        let Some((clip, _)) = self.ara_selected_clips().first().copied() else {
            self.reject("Select a clip that is edited with an ARA plugin".to_string());
            return false;
        };
        self.ara_open_editor(AraEditorTarget::Clip(clip))
    }

    /// Detach ARA Edit: takes the edit off the selected clips, one undo step. With `keep_sound`
    /// each becomes a plain clip on the audio the plugin made; without it the clip plays its own
    /// file again.
    pub fn ara_detach_selected(&mut self, keep_sound: bool) -> bool {
        let selected = self.ara_selected_clips();
        if selected.is_empty() {
            self.reject("Select a clip that is edited with an ARA plugin".to_string());
            return false;
        }
        if keep_sound {
            let busy = self.ara_calculating();
            if selected.iter().any(|(_, edit)| busy.contains(edit)) {
                self.reject(
                    "The ARA edit is still being calculated: wait for CALC to end".to_string(),
                );
                return false;
            }
        }
        let clips = selected.into_iter().map(|(clip, _)| clip).collect();
        self.apply_command(Command::Ara(AraCommand::Detach { clips, keep_sound }))
            .is_ok()
    }

    /// Make ARA Edit Unique: the selected ARA clips get an edit of their own, cloned from the one
    /// they share with other clips (one undo step).
    pub fn ara_make_unique_selected(&mut self) -> bool {
        let clips: Vec<ClipId> = self
            .ara_selected_clips()
            .into_iter()
            .map(|(clip, _)| clip)
            .collect();
        if clips.is_empty() {
            self.reject("Select a clip that is edited with an ARA plugin".to_string());
            return false;
        }
        self.apply_command(Command::Ara(AraCommand::MakeUnique { clips }))
            .is_ok()
    }

    /// Reload ARA Plugin: starts the plugin of the selected ARA clips again when it failed,
    /// crashed or is missing. A plugin that runs is left alone, and the user is told so.
    pub fn ara_reload_selected(&mut self) -> bool {
        let selected = self.ara_selected_clips();
        if selected.is_empty() {
            self.reject("Select a clip that is edited with an ARA plugin".to_string());
            return false;
        }
        let plugins: BTreeSet<PluginRef> = selected
            .iter()
            .filter_map(|(_, edit)| self.doc().ara.edits.get(edit).map(|e| e.plugin.clone()))
            .collect();
        let mut any = false;
        for plugin in plugins {
            any |= self.ara_reload(&plugin);
        }
        if !any {
            self.reject("The ARA plugin is running: there is nothing to reload".to_string());
        }
        any
    }
}

/// What the plugin's factory says about itself, as the song keeps it.
fn session_info(a: &AraInfo) -> AraSessionInfo {
    AraSessionInfo {
        name: a.name.clone(),
        vendor: a.vendor.clone(),
        version: a.version.clone(),
        url: a.url.clone(),
        archive_id: a.archive_id.clone(),
    }
}
