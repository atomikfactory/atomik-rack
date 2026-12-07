//! The library as the assistant sees it: ids for items, and what an id holds.
//!
//! `library_items` gives every item it lists an **id** (`lib1`, `lib2`, ...): opaque, and the
//! same for the whole conversation (the same file is always the same id). This table is the only
//! place that knows which file an id stands for, so no path ever reaches the model, and an op can
//! only name an item the model was shown. [`AssistLibrary`] is what the op compiler reads items
//! through: it opens the file again at compile time (so a moved or deleted item is an error
//! sentence for the model, and a card that waits is compiled again on accept against what the
//! library holds then).

use super::text::quote;
use atomik_device_sdk::Registry;
use atomik_library::{FileKind, LibrarySection, classify};
use atomik_model::assist_compile::{LibraryContent, LibraryItems};
use atomik_model::{load_clip_file, load_device_item, read_document_text};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The largest item file the assistant reads.
pub(crate) const MAX_ITEM_BYTES: u64 = 8 * 1024 * 1024;

/// What an id stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LibraryRecord {
    /// The item file (never shown to the model).
    pub(crate) path: PathBuf,
    /// The kind of file.
    pub(crate) kind: FileKind,
    /// The section it was listed in.
    pub(crate) section: LibrarySection,
    /// The item's name (the file name without its extension).
    pub(crate) name: String,
}

/// The ids handed out in a conversation.
#[derive(Debug, Default)]
pub struct LibraryIds {
    by_id: BTreeMap<String, LibraryRecord>,
    by_path: BTreeMap<PathBuf, String>,
    next: u32,
}

impl LibraryIds {
    /// The id of the item at `path`: the one it already has, or a new one.
    pub(crate) fn id_for(
        &mut self,
        path: &Path,
        kind: FileKind,
        section: LibrarySection,
        name: &str,
    ) -> String {
        if let Some(id) = self.by_path.get(path) {
            return id.clone();
        }
        self.next += 1;
        let id = format!("lib{}", self.next);
        self.by_id.insert(
            id.clone(),
            LibraryRecord {
                path: path.to_path_buf(),
                kind,
                section,
                name: name.to_owned(),
            },
        );
        self.by_path.insert(path.to_path_buf(), id.clone());
        id
    }

    /// What `id` stands for.
    pub(crate) fn record(&self, id: &str) -> Option<&LibraryRecord> {
        self.by_id.get(id)
    }

    /// How many ids were handed out.
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// Whether no id was handed out.
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

/// The op compiler's view of the library: ids from a conversation, files read on demand.
pub(crate) struct AssistLibrary<'a> {
    /// The ids of the conversation.
    pub(crate) ids: &'a LibraryIds,
    /// The devices (a patch is read against them).
    pub(crate) registry: &'a Registry,
}

impl LibraryItems for AssistLibrary<'_> {
    fn content(&self, id: &str) -> Result<LibraryContent, String> {
        let record = self.ids.record(id).ok_or_else(|| {
            format!(
                "`{id}` is not a library item of this conversation: list the library with library_items and use the ids it gives"
            )
        })?;
        let name = record.name.clone();
        let shown = quote(&name);
        let gone = || {
            format!(
                "the library item {shown} ({id}) is gone or has moved: list the library again with library_items"
            )
        };
        // A file that changed its kind (or became a link to somewhere else) is not the item the
        // model was shown.
        let meta = std::fs::symlink_metadata(&record.path).map_err(|_| gone())?;
        if !meta.is_file() || classify(&record.path, false) != Some(record.kind) {
            return Err(gone());
        }
        if meta.len() > MAX_ITEM_BYTES {
            return Err(format!(
                "the library item {shown} ({id}) is too large for the assistant to load"
            ));
        }
        match record.kind {
            FileKind::Patch | FileKind::Container => {
                let text = read_document_text(&record.path).map_err(|_| gone())?;
                let snapshot = load_device_item(&text, self.registry).map_err(|e| {
                    format!("the library item {shown} ({id}) cannot be loaded: {e}")
                })?;
                Ok(LibraryContent::Patch {
                    name,
                    snapshot: Box::new(snapshot),
                })
            }
            FileKind::Clip => {
                let text = read_document_text(&record.path).map_err(|_| gone())?;
                let file = load_clip_file(&text).map_err(|e| {
                    format!("the library item {shown} ({id}) cannot be loaded: {e}")
                })?;
                Ok(LibraryContent::Clip {
                    name,
                    clip: Box::new(file.clip),
                })
            }
            FileKind::Audio(_) => Err(format!(
                "{shown} ({id}) is an audio loop: the assistant cannot place audio files; tell the user to drag it into the arrangement"
            )),
            _ => Err(format!(
                "{shown} ({id}) is not an item the assistant places"
            )),
        }
    }
}
