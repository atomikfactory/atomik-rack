//! The library for the assistant: what `library_items` lists.
//!
//! The listing reads the user's library folder (`Patches`, `Containers`, `Clips`) and the factory
//! content with the same rules as the file browser: the same sections, the same item kinds, the
//! same search language ([`atomik_library::Query`]: words, `#tag`, `fav`, `cat:`, `author:`),
//! the user's own favourites, tags and categories and the factory's. Nothing else is listed:
//! no project, no folder of the user's disk. Links are not followed, so nothing outside the two
//! folders can show up.
//!
//! Every returned item gets an id for the conversation ([`crate::assist::LibraryIds`]); the model
//! sees ids and names, never paths. The walk is bounded (depth, files) and the files are read
//! only for the rows that are returned (at most the call's limit).

use super::*;
use crate::assist::tools::{LibraryEntry, LibraryListing, LibraryQuery};
use atomik_library::{FileKind, FileRow, ItemInfo, LibrarySection, Query, classify};
use atomik_model::{ItemKind, summarize_item};

/// The deepest sub-folder level walked below a section folder.
const MAX_DEPTH: usize = 8;
/// The most files one walk looks at.
const MAX_FILES: usize = 5_000;
/// The largest item file read for its one-line summary.
const MAX_SUMMARY_BYTES: u64 = 1024 * 1024;
/// The sections a listing covers, in order.
const SECTIONS: [LibrarySection; 3] = [
    LibrarySection::Patches,
    LibrarySection::Containers,
    LibrarySection::Clips,
];

/// A file the walk found.
struct Found {
    path: PathBuf,
    kind: FileKind,
    section: LibrarySection,
    name: String,
    size: u64,
    factory: bool,
}

/// A found file with its marks: favourite, tags, categories, author.
type Marked = (Found, bool, Vec<String>, Vec<String>, String);

/// Every item file of `section` below `dir`, depth first, no links followed.
fn walk(dir: &Path, section: LibrarySection, factory: bool, depth: usize, out: &mut Vec<Found>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            if depth < MAX_DEPTH {
                walk(&path, section, factory, depth + 1, out);
            }
            continue;
        }
        if let Some(kind) = classify(&path, false).filter(|k| section.accepts(*k)) {
            let name = path
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            out.push(Found {
                size: entry.metadata().map_or(0, |m| m.len()),
                path,
                kind,
                section,
                name,
                factory,
            });
        }
    }
}

fn kind_word(kind: FileKind) -> &'static str {
    match kind {
        FileKind::Patch => "patch",
        FileKind::Container => "container",
        FileKind::Clip => "clip",
        FileKind::Audio(_) => "audio",
        _ => "item",
    }
}

impl<S: EngineSink> AppCore<S> {
    /// The library items that match `query`, each with its id in this conversation (see the
    /// module docs). `available` is false when there is neither a library folder nor factory
    /// content.
    pub(crate) fn assist_library_list(&mut self, query: &LibraryQuery) -> LibraryListing {
        let library = self.library_root();
        let factory = self.factory_root();
        if library.is_none() && factory.is_none() {
            return LibraryListing::default();
        }
        let sections: Vec<LibrarySection> = match query.section {
            Some(s) => vec![s],
            None => SECTIONS.to_vec(),
        };
        let mut found = Vec::new();
        for section in sections {
            if !SECTIONS.contains(&section) {
                continue;
            }
            if let (Some(root), Some(name)) = (&library, section.folder_name()) {
                walk(&root.join(name), section, false, 0, &mut found);
            }
            if factory.is_some()
                && let Some(folder) = self.factory_folder(section)
            {
                walk(&folder, section, true, 0, &mut found);
            }
        }
        // A factory folder inside the library folder is walked once.
        found.sort_by(|a, b| a.path.cmp(&b.path));
        found.dedup_by(|a, b| a.path == b.path);
        let parsed = Query::parse(&query.query);
        let mut rows: Vec<Marked> = Vec::new();
        for f in found {
            let (favorite, tags, categories, author) = self.item_marks(&f.path);
            let row = FileRow {
                path: f.path.clone(),
                name: f.name.clone(),
                kind: f.kind,
                size: f.size,
                info: None,
                item: Some(ItemInfo::default()),
                favorite,
                tags: tags.clone(),
                author: author.clone(),
                categories: categories.clone(),
            };
            if parsed.matches(&row) {
                rows.push((f, favorite, tags, categories, author));
            }
        }
        // Sections in tree order, the user's own items before the factory's, then by name.
        rows.sort_by_cached_key(|(f, ..)| {
            (
                f.section,
                f.factory,
                f.name.to_lowercase(),
                f.path.to_string_lossy().to_lowercase(),
            )
        });
        let matched = rows.len();
        let mut entries = Vec::new();
        for (f, favorite, tags, categories, author) in rows.into_iter().take(query.limit) {
            let id = self
                .assist
                .library
                .id_for(&f.path, f.kind, f.section, &f.name);
            entries.push(self.library_entry(id, &f, favorite, tags, categories, author));
        }
        LibraryListing {
            entries,
            matched,
            available: true,
        }
    }

    /// The row of one item: what its file says about it, and whether the assistant can place it.
    fn library_entry(
        &self,
        id: String,
        f: &Found,
        favorite: bool,
        tags: Vec<String>,
        categories: Vec<String>,
        author: String,
    ) -> LibraryEntry {
        let item_kind = match f.kind {
            FileKind::Patch => Some(ItemKind::Patch),
            FileKind::Container => Some(ItemKind::Container),
            FileKind::Clip => Some(ItemKind::Clip),
            _ => None,
        };
        let summary = item_kind
            .filter(|_| f.size <= MAX_SUMMARY_BYTES)
            .and_then(|k| std::fs::read_to_string(&f.path).ok().map(|t| (k, t)))
            .and_then(|(k, text)| summarize_item(k, &text));
        let (detail, device_type) = match &summary {
            Some(s) => (s.detail.clone(), s.device_type.clone()),
            None => (String::new(), None),
        };
        let device = device_type.as_ref().and_then(|t| {
            self.registry
                .descriptor(t)
                .map(|d| (t.clone(), d.name.to_owned()))
        });
        let refused = match f.kind {
            FileKind::Audio(_) => Some("an audio loop: the user drags it in"),
            FileKind::Container => Some("a container: the user loads it from the library"),
            _ if summary.is_none() => Some("cannot be read"),
            FileKind::Patch => match (&device_type, &device) {
                (None, _) => Some("holds several devices: the user loads it from the library"),
                (Some(_), None) => Some("for a plugin or a device this app lacks"),
                (Some(t), Some(_)) if self.registry.is_plugin(t) => Some("for a plugin"),
                _ => None,
            },
            _ => None,
        };
        LibraryEntry {
            id,
            section: f.section,
            kind: kind_word(f.kind),
            name: f.name.clone(),
            device,
            detail,
            refused,
            favorite,
            tags,
            categories,
            author,
            factory: f.factory,
        }
    }
}
