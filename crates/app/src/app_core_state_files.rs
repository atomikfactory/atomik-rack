//! Plugin states kept as files of the project bundle (project format 48), in the app.
//!
//! A plugin state above `atomik_model::INLINE_STATE_BYTES` is not in the project text: it is a
//! file `PluginState/<sha256>.state` of the bundle (see `atomik_model::plugin_state_file`). This
//! module is the app's side of that:
//!
//! * **Opening** reads the files the text names through [`bundle_source`] (the bundle of the
//!   project file, or the recovery folder for a snapshot). A file that is missing is a load
//!   warning and the plugin starts without its state; one that is not what its name says
//!   refuses the project, so a damaged state is never loaded. The memory the states of a project
//!   may take together follows the machine ([`crate::memory_limits::plugin_state_budget_for`]).
//! * **Saving** writes the files the saved text names ([`write_state_files`]) before the text
//!   itself, from the states the document holds, so a copy of the bundle (Save As, Collect
//!   Files, an archive, a template) needs nothing from the old one. A file that is there with
//!   the right size is not written again.
//! * **Capturing** refuses a state that would take the project over the memory budget, like it
//!   refuses one over a model cap (the device keeps its last good state and the notice names the
//!   size).
//!
//! The state is held by reference everywhere it travels: the document, every undo step that
//! replaced it and the save worker share one allocation (`Arc<PluginStateBlob>`); nothing here
//! copies the bytes.

use super::plugins::TooLarge;
use super::*;
use atomik_audio_file::{AudioFileError, Bundle};
use atomik_model::{
    DeviceKey, ModelError, RackDoc, StateFile, StateFileError, StateFileRef, StateFiles,
    load_project_with_state_files,
};
use atomik_render::bundle::existing_bundle_root;
use std::path::{Path, PathBuf};

/// A source of state files over the bundle folders `roots` (the first that has a file gives it;
/// none: no file is there), with the
/// ceiling `memory_limit` for the states of the project together.
pub(crate) fn bundle_source(roots: Vec<PathBuf>, memory_limit: u64) -> StateFiles {
    let bundles: Vec<Bundle> = roots.iter().filter_map(|r| Bundle::open(r).ok()).collect();
    StateFiles {
        read: Box::new(move |r: &StateFileRef| {
            let Some(bundle) = bundles.iter().find(|b| b.state_exists(&r.hash)) else {
                return Err(StateFileError::Missing);
            };
            bundle
                .read_state_file(&r.hash, r.bytes)
                .map_err(|e| StateFileError::Bad(e.to_string()))
        }),
        memory_limit,
    }
}

/// A source that has no file: a project is read for its structure only (a card's picture, a
/// template's preview), and the states it names are left out.
pub(crate) fn no_files() -> StateFiles {
    bundle_source(Vec::new(), u64::MAX)
}

/// Stores each of `files` as `PluginState/<hash>.state` of `bundle` (nothing where a file of the
/// name and size is there).
///
/// # Errors
/// A file cannot be written.
pub(crate) fn write_state_files(
    bundle: &Bundle,
    files: &[StateFile],
) -> Result<(), AudioFileError> {
    for f in files {
        bundle.write_state_file(&f.name.hash, &f.blob.0)?;
    }
    Ok(())
}

/// The names of `files`, as the set the bundle's orphan sweep keeps.
pub(crate) fn state_names(files: &[StateFile]) -> std::collections::BTreeSet<String> {
    files.iter().map(|f| f.name.hash.clone()).collect()
}

impl<S: EngineSink> AppCore<S> {
    /// The most the plugin states of a project may hold together on this machine, in bytes.
    pub fn plugin_state_budget(&self) -> u64 {
        crate::memory_limits::plugin_state_budget_for(self.memory_info().total)
    }

    /// Loads project text read from `file` (none: from nowhere), reading the state files it names
    /// from the bundle of `file`, else from the bundle a template or a recovery snapshot is being
    /// opened from, else from `more` (the folder of a recovery snapshot). The same as
    /// [`atomik_model::load_project_with_warnings`] for a project that names none.
    pub(super) fn load_project_text(
        &self,
        json: &str,
        file: Option<&Path>,
        more: &[PathBuf],
    ) -> Result<(RackDoc, Vec<String>), ModelError> {
        let mut roots: Vec<PathBuf> = file.and_then(existing_bundle_root).into_iter().collect();
        roots.extend(self.audio.adopt_from.clone());
        roots.extend(more.iter().cloned());
        load_project_with_state_files(
            json,
            &self.registry,
            bundle_source(roots, self.plugin_state_budget()),
        )
    }

    /// Whether the project keeps files in a bundle folder: audio it uses, or a plugin state that
    /// is a file when saved.
    pub(super) fn has_bundle_files(&self) -> bool {
        !self.document.referenced_assets().is_empty() || self.doc().uses_state_files()
    }

    /// The refusal of a state of `len` bytes for the plugin device `key` that the memory of this
    /// machine gives, when the plugin states of the project would take more than
    /// [`AppCore::plugin_state_budget`] (the model's caps are checked by the document).
    pub(super) fn state_budget_refusal(&self, key: &DeviceKey, len: u64) -> Option<TooLarge> {
        let budget = self.plugin_state_budget();
        let total = self.doc().plugin_state_total(Some(key)) + len;
        (total > budget).then_some(TooLarge {
            bytes: total,
            limit: budget,
            project: true,
            frame: false,
        })
    }
}
