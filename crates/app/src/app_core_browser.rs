//! The file browser: answers the panel's [`BrowseAction`]s with folder listings, header
//! probes and previews run on worker threads, and keeps the user's library database
//! (favourites, tags, bookmarked folders).
//!
//! The UI thread never touches the disk here: listings, probes, preview decoding and library
//! saves run on workers whose results are applied in [`AppCore::frame`]. The one exception is
//! the library file, read once in [`AppCore::set_library_path`] (a small file, at start-up) and
//! written synchronously by [`AppCore::flush_library`] on exit.
//!
//! # How the pieces fit
//!
//! * Every listing, walk and file-set lookup carries a generation; a newer `Show` makes older
//!   answers stale and they are dropped (and a running walk stops).
//! * A preview starts on the UI thread: the ring is created, its stream goes to the engine at
//!   once and the feed goes to the decoder thread, so the sound begins as soon as the first
//!   chunk is decoded. The panel shows progress from the stream's monitor.
//! * The library sections list from the library folder: **Devices** is built from the registry on
//!   the UI thread (virtual rows whose path is a device URI), the other sections are a walk over
//!   `<library>/<Section>` that keeps the items of the section. A device URI is never handed to
//!   a worker as a path: collections split them off ([`split_devices`]) and the probe skips them.
//! * Library changes mark the database dirty; the next frame hands a JSON snapshot to the saver
//!   thread (one write in flight, the newest snapshot wins).

use super::{AppCore, LoadTarget};
use crate::browser_index::IndexJob;
use crate::browser_workers::{
    BrowseJob, BrowseMsg, CopyAssets, PreviewJob, WalkScope, Workers, home_dir, split_devices,
};
use crate::factory::Factory;
use crate::library_store::{LibrarySaver, Loaded, load};
use crate::sink::EngineSink;
use atomik_engine::{PreviewMonitor, preview_channel};
#[cfg(test)]
use atomik_library::AudioInfo;
use atomik_library::{
    DevicePalette, FileKind, FileRow, ItemInfo, LibraryDb, LibrarySection, PathKey, Tag, classify,
    device_type_of, preset_of, preset_uri,
};
#[cfg(test)]
use atomik_ui::TreeChild;
use atomik_ui::{
    BrowseAction, DetailData, FileBrowserView, Place, PlacesData, device_rows, plugin_device_rows,
};
use std::path::{Path, PathBuf};

/// The browser index file, beside the library file.
pub(crate) const INDEX_FILE: &str = "browser-index.json";
/// The device palette file, beside the library file.
pub(crate) const PALETTE_FILE: &str = "device-palette.json";

/// The preview that is playing (or about to).
struct ActivePreview {
    path: PathBuf,
    monitor: PreviewMonitor,
    /// Source frames in the file, once the decoder has opened it and the header says.
    total: Option<u64>,
    /// The decoder opened the file (until then a failure means no sound at all).
    opened: bool,
}

/// What the core pushed into the panel, recorded in tests (the view has no row getters).
#[cfg(test)]
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ViewCall {
    SetRows(Vec<FileRow>),
    AppendRows(Vec<FileRow>),
    PatchMarks(Vec<(PathBuf, bool, Vec<String>)>),
    PatchMeta(Vec<(PathBuf, String, Vec<String>)>),
    PatchInfo(Vec<(PathBuf, AudioInfo)>),
    PatchItemInfo(Vec<(PathBuf, ItemInfo)>),
    SetPlaces(PlacesData),
    SetChildren(PathBuf, Vec<TreeChild>),
    Detail(PathBuf, Option<f64>, Vec<f32>),
    Thumb(PathBuf, u64, Vec<u8>),
    Select(PathBuf),
}

/// The browser's worker channels, generations, preview and library state.
pub(crate) struct BrowserState {
    visible: bool,
    /// The first show has listed the roots and the first folder.
    shown: bool,
    /// The folder the list shows (or showed last, while a collection is shown).
    folder: Option<PathBuf>,
    /// The folder to open on the first show.
    restore: Option<PathBuf>,
    /// A folder to fall back to when `restore` cannot be listed.
    fallback: Option<(PathBuf, PathBuf)>,
    roots: Vec<PathBuf>,
    db: LibraryDb,
    /// Counts the changes made to `db` here (not the ones adopted from another song), so a
    /// workspace can tell which song changed the library.
    revision: u64,
    lib_path: Option<PathBuf>,
    /// The library folder (`<root>/Patches`, `Containers`, `Clips`, `Projects`); `None` while
    /// unknown.
    library_root: Option<PathBuf>,
    /// The factory library that ships with the application (read-only), when it was found.
    factory: Option<Factory>,
    /// The database changed since the last snapshot was handed to the saver.
    dirty: bool,
    /// The file must not be overwritten this session (newer version, unreadable).
    locked: bool,
    saver: Option<LibrarySaver>,
    workers: Option<Workers>,
    /// Jobs submitted whose `Done` has not arrived.
    jobs: usize,
    /// A saved library item to select once the list that shows it arrives.
    select_after: Option<PathBuf>,
    /// The row of `select_after` is a new item: its rename entry opens when it is selected.
    offer_name: bool,
    /// A project the user asked to open from the library: the shell asks about unsaved
    /// changes, then opens it.
    open_request: Option<PathBuf>,
    /// The item file the last Save to Library wrote.
    last_saved: Option<PathBuf>,
    /// The panel started a rename entry the user should type into.
    focus_request: bool,
    /// The device rows of the favourites or tag place being listed (built from the registry,
    /// shown with the answer of the stat job).
    collection_devices: Vec<FileRow>,
    /// Paths of the audio rows the list holds (to patch marks after a library change).
    shown_paths: Vec<PathBuf>,
    /// The devices the user hid from the palette (`device-palette.json` beside the library
    /// file).
    palette: DevicePalette,
    /// Where the palette is saved (`None`: kept in memory only).
    palette_path: Option<PathBuf>,
    palette_saver: Option<LibrarySaver>,
    /// The palette file must not be overwritten this session (newer version, unreadable).
    palette_locked: bool,
    /// Hidden devices are listed anyway (a view setting, not saved).
    show_hidden_devices: bool,
    /// The browser index was walked since the locations last changed.
    index_fresh: bool,
    /// The followed locations the last walk could not reach.
    index_offline: Vec<PathBuf>,
    preview: Option<ActivePreview>,
    /// Every push into the panel (tests).
    #[cfg(test)]
    pub(crate) trace: Vec<ViewCall>,
    /// The paths of every stat job submitted (tests).
    #[cfg(test)]
    pub(crate) stat_paths: Vec<Vec<PathBuf>>,
    /// Every path queued for the probe worker (tests).
    #[cfg(test)]
    pub(crate) probed: Vec<PathBuf>,
    /// The last `set_preview` (tests).
    #[cfg(test)]
    pub(crate) last_preview: Option<(Option<PathBuf>, f32)>,
}

impl Default for BrowserState {
    fn default() -> Self {
        Self {
            visible: false,
            shown: false,
            folder: None,
            restore: None,
            fallback: None,
            roots: Vec::new(),
            db: LibraryDb::new(),
            revision: 0,
            lib_path: None,
            library_root: None,
            factory: None,
            dirty: false,
            locked: false,
            saver: None,
            workers: None,
            jobs: 0,
            select_after: None,
            offer_name: false,
            open_request: None,
            last_saved: None,
            focus_request: false,
            collection_devices: Vec::new(),
            shown_paths: Vec::new(),
            palette: DevicePalette::new(),
            palette_path: None,
            palette_saver: None,
            palette_locked: false,
            show_hidden_devices: false,
            index_fresh: false,
            index_offline: Vec::new(),
            preview: None,
            #[cfg(test)]
            trace: Vec::new(),
            #[cfg(test)]
            stat_paths: Vec::new(),
            #[cfg(test)]
            probed: Vec::new(),
            #[cfg(test)]
            last_preview: None,
        }
    }
}

impl BrowserState {
    fn workers(&mut self) -> &Workers {
        let index_file = self.lib_path.as_ref().map(|p| p.with_file_name(INDEX_FILE));
        self.workers
            .get_or_insert_with(|| Workers::spawn(index_file))
    }

    fn try_next(&self) -> Option<BrowseMsg> {
        self.workers.as_ref()?.rx.try_recv().ok()
    }

    /// The library file is saved this session.
    fn writable(&self) -> bool {
        self.lib_path.is_some() && !self.locked
    }

    fn saver(&mut self) -> Option<&mut LibrarySaver> {
        let path = self.lib_path.clone()?;
        Some(self.saver.get_or_insert_with(|| LibrarySaver::spawn(path)))
    }

    fn saving(&self) -> bool {
        self.saver.as_ref().is_some_and(LibrarySaver::in_flight)
    }
}

fn path_of(key: &PathKey) -> PathBuf {
    PathBuf::from(key.as_str())
}

impl<S: EngineSink> AppCore<S> {
    /// The file browser panel.
    pub fn file_browser(&self) -> &FileBrowserView {
        &self.file_browser
    }

    /// The file browser panel, mutably (bounds, scale, focus, width).
    pub fn file_browser_mut(&mut self) -> &mut FileBrowserView {
        &mut self.file_browser
    }

    /// Where the library database lives (`<config_dir>/library.json`); `None` keeps it in
    /// memory only (tests). Loads it now: a damaged file is renamed `library.json.bad`, a fresh
    /// database is used and a status message says so. A file from a newer version is never
    /// overwritten this session.
    pub fn set_library_path(&mut self, path: Option<PathBuf>) {
        let b = &mut self.browser;
        b.saver = None;
        b.dirty = false;
        b.locked = false;
        b.db = LibraryDb::new();
        let mut message = None;
        if let Some(p) = &path {
            match load(p) {
                Loaded::Db(db) => b.db = db,
                Loaded::Missing => {}
                Loaded::Corrupt { moved_to, detail } => {
                    message = Some(match moved_to {
                        Some(bad) => format!(
                            "the library file was damaged ({detail}); it was moved to {} and a new library started",
                            bad.display()
                        ),
                        None => format!(
                            "the library file was damaged ({detail}); a new library started"
                        ),
                    });
                }
                Loaded::Newer(version) => {
                    b.locked = true;
                    message = Some(format!(
                        "the library file was written by a newer version ({version}); changes to favourites and tags will not be saved"
                    ));
                }
                Loaded::Unreadable(why) => {
                    b.locked = true;
                    message = Some(format!(
                        "the library file cannot be read ({why}); changes to favourites and tags will not be saved"
                    ));
                }
            }
        }
        b.palette = DevicePalette::new();
        b.palette_saver = None;
        b.palette_locked = false;
        b.palette_path = path.as_ref().map(|p| p.with_file_name(PALETTE_FILE));
        let mut palette_message = None;
        if let Some(file) = b.palette_path.clone() {
            match std::fs::read_to_string(&file) {
                Ok(text) => match DevicePalette::from_json(&text) {
                    Ok(palette) => b.palette = palette,
                    Err(e) => {
                        b.palette_locked = true;
                        palette_message = Some(format!(
                            "the device palette file cannot be used ({e}); hiding devices will not be saved"
                        ));
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    b.palette_locked = true;
                    palette_message = Some(format!(
                        "the device palette file cannot be read ({e}); hiding devices will not be saved"
                    ));
                }
            }
        }
        b.lib_path = path;
        b.index_fresh = false;
        if let Some(m) = message {
            self.report(m);
        }
        if let Some(m) = palette_message {
            self.report(m);
        }
        self.sync_palette_views();
        if self.browser.shown {
            self.refresh_places();
            self.reshow_collection();
        }
    }

    /// How many times the library was changed in this song (see
    /// [`Self::adopt_library`]).
    pub fn library_revision(&self) -> u64 {
        self.browser.revision
    }

    /// A copy of the favourites, tags, lists and places, for the other open songs.
    pub fn library_copy(&self) -> atomik_library::LibraryDb {
        self.browser.db.clone()
    }

    /// Takes the favourites, tags, lists and places another song changed (the file browser
    /// repaints its marks and Places). The other song writes the file, so nothing is saved here.
    pub fn adopt_library(&mut self, db: atomik_library::LibraryDb) {
        if self.browser.db == db {
            return;
        }
        self.browser.db = db;
        let (revision, dirty) = (self.browser.revision, self.browser.dirty);
        let shown = self.browser.shown_paths.clone();
        self.library_changed(&shown);
        self.browser.revision = revision;
        self.browser.dirty = dirty;
    }

    /// The library folder, or `None` while unknown.
    pub fn library_root(&self) -> Option<PathBuf> {
        self.browser.library_root.clone()
    }

    /// Sets the library folder (the shell resolves it from the run's option, the Workflow
    /// setting and the default). The panel is told, so it renames only below it, and a library
    /// section on show is listed again.
    pub fn set_library_root(&mut self, root: Option<PathBuf>) {
        if self.browser.library_root == root {
            return;
        }
        self.browser.library_root.clone_from(&root);
        self.browser.index_fresh = false;
        self.file_browser.set_library_folder(root);
        if self.browser.shown
            && let Some(place @ (Place::Library(_) | Place::AllLocations)) =
                self.file_browser.location().cloned()
        {
            self.show(place);
        }
    }

    /// The factory folder, when the application found one.
    pub fn factory_root(&self) -> Option<PathBuf> {
        self.browser
            .factory
            .as_ref()
            .map(|f| f.root().to_path_buf())
    }

    /// The folder of the factory section `section`, when there is one.
    pub(super) fn factory_folder(&self, section: LibrarySection) -> Option<PathBuf> {
        self.browser.factory.as_ref()?.folder(section)
    }

    /// Whether `path` is the factory folder or inside it (items there are read-only).
    pub fn in_factory(&self, path: &Path) -> bool {
        self.browser
            .factory
            .as_ref()
            .is_some_and(|f| f.contains(path))
    }

    /// Sets the factory folder (`None`: the application has none). Its manifest is read now (a
    /// small file at start-up, like the library file); one that cannot be read is logged and
    /// the items show without marks. The Factory entries of the tree follow, and a factory
    /// section on show is listed again.
    pub fn set_factory_root(&mut self, root: Option<PathBuf>) {
        let factory = root.and_then(|root| match Factory::open(&root) {
            Ok(factory) => Some(factory),
            Err(e) => {
                log::warn!("factory library {}: {e}", root.display());
                Factory::without_marks(&root).ok()
            }
        });
        self.browser.factory = factory;
        if !self.browser.shown {
            return;
        }
        self.refresh_places();
        if let Some(Place::Factory(section)) = self.file_browser.location().cloned() {
            if self.factory_folder(section).is_some() {
                self.show(Place::Factory(section));
            } else {
                self.show(Place::Library(section));
            }
        }
    }

    /// Shows the library `section` and selects the row of `path` once it is listed, when the
    /// panel shows. Returns whether it did (otherwise the caller says so in the status line).
    pub(super) fn show_saved(&mut self, section: LibrarySection, path: PathBuf) -> bool {
        self.browser.last_saved = Some(path.clone());
        if !self.browser.visible {
            return false;
        }
        self.show(Place::Library(section));
        self.browser.select_after = Some(path);
        self.browser.offer_name = true;
        true
    }

    /// Shows `place` in the file browser (which the caller has made visible).
    pub(super) fn show_place(&mut self, place: Place) {
        if self.browser.shown {
            self.show(place);
        }
    }

    /// Shows the folder `folder` in the file browser (which the caller has made visible).
    pub(super) fn show_folder(&mut self, folder: PathBuf) {
        if self.browser.shown {
            self.show(Place::Folder(folder));
        }
    }

    /// Lists the shown place again and selects the row of the renamed item `path` once it is
    /// there (without opening another rename entry).
    pub(super) fn show_renamed(&mut self, path: PathBuf) {
        if let Some(place) = self.file_browser.location().cloned() {
            self.show(place);
            self.browser.select_after = Some(path);
            self.browser.offer_name = false;
        }
    }

    /// The favourite flag and tags of `path` in the library database (tests).
    #[cfg(test)]
    pub(crate) fn library_mark(&self, path: &std::path::Path) -> atomik_library::Mark {
        self.browser.db.mark(path)
    }

    /// Puts the library item `path` in `category` (replacing its categories) when the file is
    /// inside the library folder; elsewhere nothing happens, as the browser lists only the
    /// library's own items.
    pub(super) fn categorise_in_library(&mut self, path: &std::path::Path, category: &str) {
        let inside = self
            .browser
            .library_root
            .as_ref()
            .is_some_and(|root| path.starts_with(root));
        if !inside {
            return;
        }
        let Ok(tag) = Tag::new(category) else {
            return;
        };
        if self
            .browser
            .db
            .set_categories(path, std::slice::from_ref(&tag))
        {
            self.library_changed(&[path.to_path_buf()]);
        }
    }

    /// Moves the favourite flag and tags of a renamed item to its new path and tells the panel.
    pub(super) fn library_moved(&mut self, from: &std::path::Path, to: &std::path::Path) {
        if self.browser.db.move_path(from, to) {
            self.library_changed(&[from.to_path_buf(), to.to_path_buf()]);
        }
    }

    /// Forgets the marks of a deleted item and lists the place again.
    pub(super) fn library_deleted(&mut self, path: &std::path::Path) {
        if self.browser.db.forget_path(path) {
            self.library_changed(&[path.to_path_buf()]);
        }
        if let Some(place) = self.file_browser.location().cloned() {
            self.show(place);
        }
    }

    /// A project (or an item to open as one) was picked in the library: the shell takes it
    /// once, asks about unsaved changes and opens it.
    pub fn take_open_request(&mut self) -> Option<PathBuf> {
        self.browser.open_request.take()
    }

    /// True once after the panel opened a rename entry (a saved item's name): the shell gives
    /// the panel the keys.
    pub fn take_browser_focus_request(&mut self) -> bool {
        std::mem::take(&mut self.browser.focus_request)
    }

    /// The item file the last Save to Library wrote (its audio may still be copying).
    pub fn last_saved_item(&self) -> Option<&std::path::Path> {
        self.browser.last_saved.as_deref()
    }

    pub(super) fn request_open(&mut self, path: PathBuf) {
        self.browser.open_request = Some(path);
    }

    /// Hands the audio of a saved library item to the copy worker.
    pub(super) fn copy_item_assets(&mut self, job: CopyAssets) {
        if self.browser.workers().copy_assets(job) {
            self.browser.jobs += 1;
        }
    }

    /// Tells the core whether the panel shows. The first show lists the tree roots and the
    /// last (or home) folder; hiding stops a preview.
    pub fn set_file_browser_visible(&mut self, visible: bool) {
        self.browser.visible = visible;
        if !visible {
            self.stop_preview();
            return;
        }
        if self.browser.shown {
            return;
        }
        self.browser.shown = true;
        self.submit(BrowseJob::Roots);
        self.refresh_places();
        let home = home_dir();
        let first = match self.browser.restore.take() {
            Some(folder) => {
                if let Some(home) = home {
                    self.browser.fallback = Some((folder.clone(), home));
                }
                Some(folder)
            }
            None => home,
        };
        if let Some(folder) = first {
            self.show(Place::Folder(folder));
        }
    }

    /// Whether a file browser preview (an audio file, a phrase of an item) owns the voice.
    pub(super) fn file_preview_playing(&self) -> bool {
        self.browser.preview.is_some()
    }

    /// Whether the panel shows.
    pub fn file_browser_visible(&self) -> bool {
        self.browser.visible
    }

    /// The folder the list shows, for persisting across runs.
    pub fn file_browser_folder(&self) -> Option<PathBuf> {
        self.browser
            .folder
            .clone()
            .or_else(|| self.browser.restore.clone())
    }

    /// Restores the folder shown on the first show.
    pub fn set_file_browser_folder(&mut self, folder: Option<PathBuf>) {
        self.browser.restore = folder;
    }

    /// Handles one panel request. [`BrowseAction::DragFiles`] and
    /// [`BrowseAction::LayoutChanged`] belong to the shell and are ignored here.
    pub fn browse(&mut self, action: BrowseAction) {
        match action {
            BrowseAction::Show(place) => {
                if let Place::Folder(folder) = &place {
                    self.remember_patch_folder(folder);
                }
                self.show(place)
            }
            BrowseAction::Parent => {
                if let Some(Place::Folder(path)) = self.file_browser.location()
                    && let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty())
                {
                    let parent = parent.to_path_buf();
                    self.show(Place::Folder(parent));
                }
            }
            BrowseAction::Refresh | BrowseAction::SetRecursive(_) => {
                if let Some(place) = self.file_browser.location().cloned() {
                    // Refresh walks the followed locations again.
                    if place == Place::AllLocations {
                        self.browser.index_fresh = false;
                    }
                    self.show(place);
                }
            }
            BrowseAction::HideDevices { paths, hide } => self.hide_devices(&paths, hide),
            BrowseAction::ShowHiddenDevices(on) => self.show_hidden_devices(on),
            BrowseAction::ListChildren(path) => self.submit(BrowseJob::Children(path)),
            BrowseAction::Preview(path) => {
                // Audio files, note clips, patches and containers are previewed: not a device row.
                let kind = classify(&path, false);
                let audio = device_type_of(&path).is_none()
                    && !kind.is_some_and(|k| k.is_item() || k == atomik_library::FileKind::Midi);
                if audio {
                    self.start_preview(path);
                } else if kind == Some(atomik_library::FileKind::Clip) {
                    self.preview_library_clip(&path);
                } else if kind == Some(atomik_library::FileKind::Midi) {
                    self.preview_midi_file(&path);
                } else if matches!(
                    kind,
                    Some(atomik_library::FileKind::Patch | atomik_library::FileKind::Container)
                ) {
                    self.preview_library_patch(
                        &path,
                        kind == Some(atomik_library::FileKind::Container),
                    );
                }
            }
            BrowseAction::StopPreview => self.stop_preview(),
            BrowseAction::ToggleFavorite(paths) => {
                let (plugins, paths) = self.split_plugin_paths(paths);
                let mut changed = !plugins.is_empty() && self.toggle_plugin_favourites(&plugins);
                if self.browser.db.toggle_favorite(&paths) {
                    changed = true;
                }
                if changed {
                    self.library_changed(&[paths, plugins].concat());
                }
            }
            BrowseAction::AddTag { paths, tag } => {
                if let Some(tag) = self.valid_tag(&tag) {
                    let (plugins, paths) = self.split_plugin_paths(paths);
                    let mut changed = false;
                    for path in &plugins {
                        if let Some(id) = device_type_of(path) {
                            changed |= self.plugins.user.add_tag(id, tag.as_str()).unwrap_or(false);
                        }
                    }
                    if changed {
                        self.user_changed();
                    }
                    for path in &paths {
                        changed |= self.browser.db.add_tag(path, &tag);
                    }
                    if changed {
                        self.library_changed(&[paths, plugins].concat());
                    }
                }
            }
            BrowseAction::RemoveTag { paths, tag } => {
                if let Ok(tag) = Tag::new(&tag) {
                    let (plugins, paths) = self.split_plugin_paths(paths);
                    let mut changed = false;
                    for path in &plugins {
                        if let Some(id) = device_type_of(path) {
                            changed |= self.plugins.user.remove_tag(id, tag.as_str());
                        }
                    }
                    if changed {
                        self.user_changed();
                    }
                    for path in &paths {
                        changed |= self.browser.db.remove_tag(path, &tag);
                    }
                    if changed {
                        self.library_changed(&[paths, plugins].concat());
                    }
                }
            }
            BrowseAction::RenameTag { from, to } => self.rename_tag(&from, &to),
            BrowseAction::DeleteTag(name) => {
                if let Ok(tag) = Tag::new(&name) {
                    let affected = self.tagged_shown(&tag);
                    let plugins = self.plugins.user.delete_tag(&tag);
                    if plugins {
                        self.user_changed();
                    }
                    if self.browser.db.delete_tag(&tag) || plugins {
                        self.library_changed(&affected);
                    }
                }
            }
            BrowseAction::SetAuthor { paths, author } => {
                let mut changed = false;
                for path in &paths {
                    changed |= self.browser.db.set_author(path, &author);
                }
                if changed {
                    self.library_changed(&paths);
                }
            }
            BrowseAction::SetCategories { paths, categories } => {
                self.set_categories(&paths, &categories);
            }
            BrowseAction::AddToList { paths, list } => {
                if let Some(name) = self.valid_tag(&list)
                    && self.browser.db.add_to_list(&name, &paths)
                {
                    self.library_changed(&[]);
                }
            }
            BrowseAction::RemoveFromList { paths, list } => {
                if let Ok(name) = Tag::new(&list)
                    && self.browser.db.remove_from_list(&name, &paths)
                {
                    self.library_changed(&[]);
                }
            }
            BrowseAction::NewList(list) => {
                if let Some(name) = self.valid_tag(&list) {
                    if self.browser.db.create_list(&name) {
                        self.library_changed(&[]);
                    } else {
                        self.report(format!("there is already a list called {}", name.as_str()));
                    }
                }
            }
            BrowseAction::RenameList { from, to } => self.rename_list(&from, &to),
            BrowseAction::DeleteList(list) => {
                if let Ok(name) = Tag::new(&list)
                    && self.browser.db.delete_list(&name)
                {
                    self.library_changed(&[]);
                }
            }
            BrowseAction::AddPlace(path) => {
                if self.browser.db.add_place(&path) {
                    self.browser.index_fresh = false;
                    self.library_changed(&[]);
                }
            }
            BrowseAction::RemovePlace(path) => {
                if self.browser.db.remove_place(&path) {
                    self.browser.index_fresh = false;
                    self.library_changed(&[]);
                }
            }
            BrowseAction::RequestInfo(paths) => self.queue_probe(paths),
            // Show in Folder is a request the shell hands to the platform.
            BrowseAction::SetPreviewLevel(db) => self.set_preview_db(db),
            BrowseAction::SetAutoPreview(_)
            | BrowseAction::DragFiles(_)
            | BrowseAction::Reveal(_)
            | BrowseAction::LayoutChanged => {}
            // Loading, opening, renaming and deleting library items is the library work of the app.
            // Aimed at a device, a patch is for that device: it is applied and accepted.
            BrowseAction::Load(path)
                if self.patch_browse_device().is_some()
                    && classify(&path, false) == Some(atomik_library::FileKind::Patch) =>
            {
                self.accept_patch(&path);
            }
            BrowseAction::Load(path) if preset_of(&path).is_some() => self.load_preset_row(&path),
            BrowseAction::Load(path) => self.load_library_item(&path, LoadTarget::Default),
            BrowseAction::Audition(path) => self.audition_patch(&path),
            BrowseAction::Cancel => self.cancel_patch_browse(),
            BrowseAction::OpenProject(path) => self.open_library_project(&path),
            BrowseAction::RenameItem { path, to } => self.rename_library_item(&path, &to),
            BrowseAction::DeleteItem(path) => self.delete_library_item(&path),
        }
    }

    /// True while a listing, walk, probe or preview is in flight: the shell keeps ticking
    /// frames (see `Shell::is_busy`) so results are applied without waiting for an event.
    pub fn browser_busy(&self) -> bool {
        let b = &self.browser;
        b.jobs > 0 || b.preview.is_some() || b.saving() || (b.dirty && b.writable())
    }

    /// Writes the library database now if it changed (call on exit).
    pub fn flush_library(&mut self) {
        if !self.browser.writable() {
            return;
        }
        if self.browser.dirty {
            self.hand_over_snapshot();
        }
        if let Some(saver) = &self.browser.saver {
            saver.wait_idle();
        }
        if let Some(saver) = &self.browser.palette_saver {
            saver.wait_idle();
        }
    }

    /// Per-frame work: apply worker results, feed the preview progress, poll info requests.
    pub(super) fn browser_frame(&mut self) {
        while let Some(msg) = self.browser.try_next() {
            self.apply(msg);
        }
        let wanted = self.file_browser.take_info_requests();
        self.queue_probe(wanted);
        let thumbs = self.file_browser.take_thumb_requests();
        if !thumbs.is_empty() && self.browser.workers().thumbs(thumbs) {
            self.browser.jobs += 1;
        }
        if let Some(path) = self.file_browser.take_detail_request()
            && self.browser.workers().detail(path)
        {
            self.browser.jobs += 1;
        }
        self.preview_progress();
        if let Some(error) = self
            .browser
            .saver
            .as_ref()
            .and_then(LibrarySaver::take_error)
        {
            self.report(format!("the library file could not be saved: {error}"));
        }
        if self.browser.dirty && self.browser.writable() && !self.browser.saving() {
            self.hand_over_snapshot();
        }
    }

    // ------------------------------------------------------------------ listings

    fn submit(&mut self, job: BrowseJob) {
        #[cfg(test)]
        if let BrowseJob::Stat { paths, .. } = &job {
            self.browser.stat_paths.push(paths.clone());
        }
        if self.browser.workers().browse(job) {
            self.browser.jobs += 1;
        }
    }

    fn queue_probe(&mut self, paths: Vec<PathBuf>) {
        // A device URI is not a file: nothing is read for it.
        let paths: Vec<PathBuf> = paths
            .into_iter()
            .filter(|p| device_type_of(p).is_none())
            .collect();
        #[cfg(test)]
        self.browser.probed.extend(paths.iter().cloned());
        if !paths.is_empty() && self.browser.workers().probe(paths) {
            self.browser.jobs += 1;
        }
    }

    /// Shows `place`: the view switches at once, the rows follow from a worker.
    fn show(&mut self, place: Place) {
        self.browser.select_after = None;
        let generation = self.browser.workers().bump();
        self.file_browser.set_location(place.clone());
        match place {
            Place::Folder(path) => {
                self.browser.folder = Some(path.clone());
                self.submit(BrowseJob::List {
                    generation,
                    path: path.clone(),
                });
                if self.file_browser.recursive() {
                    self.submit(BrowseJob::Walk {
                        generation,
                        root: path,
                        scope: WalkScope::Below,
                    });
                }
            }
            Place::Favorites => {
                let mut paths: Vec<PathBuf> =
                    self.browser.db.favorites().iter().map(path_of).collect();
                paths.extend(
                    self.plugins
                        .user
                        .favourite_ids()
                        .map(atomik_library::device_uri),
                );
                self.show_collection(generation, paths);
            }
            Place::Tag(name) => {
                let paths: Vec<PathBuf> = Tag::new(&name)
                    .map(|tag| {
                        let mut paths: Vec<PathBuf> =
                            self.browser.db.tagged(&tag).iter().map(path_of).collect();
                        paths.extend(
                            self.plugins
                                .user
                                .tagged(&tag)
                                .iter()
                                .map(|id| atomik_library::device_uri(id)),
                        );
                        paths
                    })
                    .unwrap_or_default();
                self.show_collection(generation, paths);
            }
            Place::AllLocations => self.show_all_locations(generation),
            Place::Library(section) => self.show_library(generation, section),
            Place::Factory(section) => self.show_factory(generation, section),
            Place::List(name) => {
                let paths: Vec<PathBuf> = Tag::new(&name)
                    .ok()
                    .and_then(|tag| {
                        self.browser
                            .db
                            .list(&tag)
                            .map(|l| l.paths().iter().map(path_of).collect())
                    })
                    .unwrap_or_default();
                self.show_collection(generation, paths);
            }
        }
    }

    /// The locations the browser index follows: the library folder and the bookmarked places.
    pub(crate) fn index_roots(&self) -> Vec<PathBuf> {
        let mut roots: Vec<PathBuf> = Vec::new();
        let own = self.browser.library_root.iter().cloned();
        for root in own.chain(self.browser.db.places().iter().cloned()) {
            if !roots.contains(&root) {
                roots.push(root);
            }
        }
        roots
    }

    /// Lists All Locations: the index rows stream in at once (the index is kept between
    /// sessions), and the followed locations are walked again behind them when they have not
    /// been since they last changed; a walk that found a difference lists the index again.
    fn show_all_locations(&mut self, generation: u64) {
        self.set_rows(Vec::new());
        let rescan = !self.browser.index_fresh;
        let roots = self.index_roots();
        let workers = self.browser.workers();
        let epoch = if rescan {
            workers.shared().next_epoch()
        } else {
            0
        };
        let job = IndexJob {
            generation,
            roots,
            list: true,
            rescan,
            epoch,
        };
        if workers.index(job) {
            self.browser.jobs += 1;
        }
    }

    /// A walk of the followed locations ended.
    fn index_scanned(
        &mut self,
        roots: &[PathBuf],
        changed: bool,
        offline: Vec<PathBuf>,
        truncated: bool,
    ) {
        // A walk of locations that have changed since is no proof the index is up to date.
        self.browser.index_fresh = roots == self.index_roots();
        let newly: Vec<String> = offline
            .iter()
            .filter(|p| !self.browser.index_offline.contains(p))
            .map(|p| p.display().to_string())
            .collect();
        if !newly.is_empty() {
            self.report(format!(
                "cannot reach {}: the files indexed there stay listed",
                newly.join(", ")
            ));
        }
        self.browser.index_offline = offline;
        if truncated {
            self.report("the browser index is full: some files are not listed".to_owned());
        }
        if changed && self.file_browser.location() == Some(&Place::AllLocations) {
            self.show(Place::AllLocations);
        }
    }

    /// Hides (or shows again) the devices among `paths` in the palette, and saves the choice.
    fn hide_devices(&mut self, paths: &[PathBuf], hide: bool) {
        let mut changed = false;
        for path in paths {
            if let Some(id) = device_type_of(path) {
                changed |= self.browser.palette.set_hidden(id, hide);
            }
        }
        if changed {
            self.palette_changed();
        }
    }

    /// Lists the hidden devices too (or not).
    fn show_hidden_devices(&mut self, on: bool) {
        if self.browser.show_hidden_devices != on {
            self.browser.show_hidden_devices = on;
            self.palette_changed();
        }
    }

    /// The device palette changed: save it, tell the views, list the devices again.
    fn palette_changed(&mut self) {
        if let Some(path) = self.browser.palette_path.clone()
            && !self.browser.palette_locked
        {
            match self.browser.palette.to_json() {
                Ok(json) => self
                    .browser
                    .palette_saver
                    .get_or_insert_with(|| LibrarySaver::spawn(path))
                    .save(json),
                Err(e) => self.report(format!("the device palette was not saved: {e}")),
            }
        }
        self.sync_palette_views();
        if let Some(place) = self.file_browser.location().cloned()
            && matches!(
                place,
                Place::Library(LibrarySection::Devices)
                    | Place::Favorites
                    | Place::Tag(_)
                    | Place::List(_)
            )
        {
            self.show(place);
        }
    }

    /// Hands the hidden devices to the file browser (to mark them) and to the rack's browser.
    pub(crate) fn sync_palette_views(&mut self) {
        let hidden: std::collections::BTreeSet<String> = self.browser.palette.hidden().clone();
        let show = self.browser.show_hidden_devices;
        self.file_browser.set_hidden_devices(
            hidden
                .iter()
                .map(|id| atomik_library::device_uri(id))
                .collect(),
            show,
        );
        self.view.set_palette_hidden(hidden, show);
        self.sync_device_favourites();
    }

    /// Hands the starred built-in devices to the rack's browser, which lists them first.
    fn sync_device_favourites(&mut self) {
        let favourites: std::collections::BTreeSet<String> = self
            .browser
            .db
            .favorites()
            .iter()
            .map(path_of)
            .filter_map(|p| device_type_of(&p).map(str::to_owned))
            .collect();
        self.view.set_palette_favourites(favourites);
    }

    /// A copy of the browser index as the workers hold it (tests).
    #[cfg(test)]
    pub(crate) fn index_snapshot(&self) -> Option<atomik_library::BrowserIndex> {
        let shared = self.browser.workers.as_ref()?.shared();
        shared.lock().map(|index| index.clone())
    }

    /// The devices hidden from the palette.
    pub fn hidden_devices(&self) -> &std::collections::BTreeSet<String> {
        self.browser.palette.hidden()
    }

    /// Lists a favourites or tag place: the files from a stat job, the device rows from the
    /// registry (a device that no longer exists is left out like a missing file).
    fn show_collection(&mut self, generation: u64, paths: Vec<PathBuf>) {
        let (files, devices) = split_devices(&paths);
        self.browser.collection_devices = self
            .all_device_rows()
            .into_iter()
            .filter(|r| device_type_of(&r.path).is_some_and(|id| devices.iter().any(|d| d == id)))
            .collect();
        self.submit(BrowseJob::Stat {
            generation,
            paths: files,
        });
    }

    /// Lists a library section. Devices come from the registry at once; the other sections
    /// are empty until the walk over `<library>/<Section>` delivers (no folder, no rows).
    fn show_library(&mut self, generation: u64, section: LibrarySection) {
        let Some(folder) = section.folder_name() else {
            let rows = self.all_device_rows();
            self.set_rows(rows);
            return;
        };
        self.set_rows(Vec::new());
        if let Some(root) = &self.browser.library_root {
            let root = root.join(folder);
            self.submit(BrowseJob::Walk {
                generation,
                root,
                scope: WalkScope::Section(section),
            });
        }
    }

    /// Lists a factory section: the walk over `<factory>/<Section>` (empty when the factory has
    /// no such folder).
    fn show_factory(&mut self, generation: u64, section: LibrarySection) {
        self.set_rows(Vec::new());
        if let Some(root) = self.factory_folder(section) {
            self.submit(BrowseJob::Walk {
                generation,
                root,
                scope: WalkScope::Section(section),
            });
        }
    }

    // ------------------------------------------------------------------ plugin rows

    /// Every row of the Devices section: the built-in devices, then the usable plugins. A plugin
    /// is keyed by its type id (`clap.<id>`, `vst3.<id>`), which a rescan keeps, so what the
    /// user hid, starred or tagged stays.
    fn all_device_rows(&self) -> Vec<FileRow> {
        let mut rows = device_rows(&self.registry);
        rows.extend(plugin_device_rows(&self.plugin_entry_infos()));
        rows
    }

    /// Adds the star and tags the user gave a plugin (the Plugin Manager's, kept in
    /// `plugins_user.json`) to a plugin row; other rows are left alone.
    fn overlay_plugin_marks(&self, row: &mut FileRow) {
        let mut favorite = row.favorite;
        self.plugin_marks_of(&row.path, &mut favorite, &mut row.tags);
        row.favorite = favorite;
    }

    /// Merges the marks of the plugin whose device path is `path` into `favorite` and `tags`.
    fn plugin_marks_of(&self, path: &Path, favorite: &mut bool, tags: &mut Vec<String>) {
        let Some(id) = device_type_of(path).filter(|id| super::library::is_plugin_type_id(id))
        else {
            return;
        };
        *favorite |= self.plugins.user.is_favourite(id);
        for tag in self.plugins.user.tags_of(id) {
            if !tags.iter().any(|t| t.to_lowercase() == tag.to_lowercase()) {
                tags.push(tag.clone());
            }
        }
    }

    /// Splits device paths into the plugins' and the others.
    fn split_plugin_paths(&self, paths: Vec<PathBuf>) -> (Vec<PathBuf>, Vec<PathBuf>) {
        paths
            .into_iter()
            .partition(|p| device_type_of(p).is_some_and(super::library::is_plugin_type_id))
    }

    /// Stars the plugins among `paths`, or unstars them when all are starred; true when
    /// something changed.
    fn toggle_plugin_favourites(&mut self, paths: &[PathBuf]) -> bool {
        let ids: Vec<&str> = paths.iter().filter_map(|p| device_type_of(p)).collect();
        let all = ids.iter().all(|id| self.plugins.user.is_favourite(id));
        let mut changed = false;
        for id in ids {
            changed |= self.plugins.user.set_favourite(id, !all);
        }
        if changed {
            self.user_changed();
        }
        changed
    }

    /// The plugins or their marks changed: the Places counts and the lists that show plugins
    /// are made again.
    pub(super) fn plugin_marks_changed(&mut self) {
        if self.file_browser.location().is_none() {
            return;
        }
        self.refresh_places();
        if let Some(
            place @ (Place::Library(LibrarySection::Devices)
            | Place::Favorites
            | Place::Tag(_)
            | Place::List(_)),
        ) = self.file_browser.location().cloned()
        {
            self.show(place);
        }
    }

    /// Lists a collection again after the library changed under it.
    fn reshow_collection(&mut self) {
        if let Some(place @ (Place::Favorites | Place::Tag(_) | Place::List(_))) =
            self.file_browser.location().cloned()
        {
            self.show(place);
        }
    }

    fn view_rows(&mut self, rows: Vec<FileRow>, append: bool) {
        #[cfg(test)]
        self.browser.trace.push(if append {
            ViewCall::AppendRows(rows.clone())
        } else {
            ViewCall::SetRows(rows.clone())
        });
        if append {
            self.file_browser.append_rows(rows);
        } else {
            self.file_browser.set_rows(rows);
        }
    }

    pub(super) fn view_preview(&mut self, path: Option<PathBuf>, progress: f32) {
        #[cfg(test)]
        {
            self.browser.last_preview = Some((path.clone(), progress));
        }
        self.file_browser.set_preview(path, progress);
    }

    fn decorated(&self, mut rows: Vec<FileRow>) -> Vec<FileRow> {
        for row in &mut rows {
            self.browser.db.decorate(row);
            self.overlay_plugin_marks(row);
            if let Some(factory) = &self.browser.factory {
                factory.decorate(row);
            }
        }
        rows
    }

    fn apply(&mut self, msg: BrowseMsg) {
        let current = self.browser.workers.as_ref().map_or(0, Workers::current);
        match msg {
            BrowseMsg::Listed {
                generation,
                path,
                result,
            } if generation == current => match result {
                Ok(rows) => self.set_rows(rows),
                Err(error) => {
                    if let Some((_, home)) = self.browser.fallback.take_if(|(f, _)| *f == path) {
                        self.show(Place::Folder(home));
                    } else {
                        self.set_rows(Vec::new());
                        self.report(error);
                    }
                }
            },
            BrowseMsg::Stats {
                generation,
                mut rows,
            } if generation == current => {
                let mut all = std::mem::take(&mut self.browser.collection_devices);
                all.append(&mut rows);
                self.set_rows(all);
            }
            BrowseMsg::Walked { generation, rows } if generation == current => {
                let rows = self.decorated(rows);
                self.browser
                    .shown_paths
                    .extend(rows.iter().map(|r| r.path.clone()));
                self.view_rows(rows, true);
                self.select_pending();
            }
            BrowseMsg::Listed { .. } | BrowseMsg::Stats { .. } | BrowseMsg::Walked { .. } => {}
            BrowseMsg::Children { path, children } => {
                #[cfg(test)]
                self.browser
                    .trace
                    .push(ViewCall::SetChildren(path.clone(), children.clone()));
                self.file_browser.set_children(&path, children);
            }
            BrowseMsg::Roots(roots) => {
                self.browser.roots = roots;
                self.refresh_places();
            }
            BrowseMsg::Info(info) => {
                #[cfg(test)]
                self.browser.trace.push(ViewCall::PatchInfo(info.clone()));
                self.file_browser.patch_info(&info);
            }
            BrowseMsg::Detail {
                path,
                tempo,
                levels,
                peaks,
            } => {
                #[cfg(test)]
                self.browser
                    .trace
                    .push(ViewCall::Detail(path.clone(), tempo, levels.clone()));
                self.file_browser.set_detail(
                    path,
                    DetailData {
                        tempo,
                        levels,
                        peaks,
                    },
                );
            }
            BrowseMsg::Thumb { path, size, levels } => {
                #[cfg(test)]
                self.browser
                    .trace
                    .push(ViewCall::Thumb(path.clone(), size, levels.clone()));
                self.file_browser.set_thumb(path, size, levels);
            }
            BrowseMsg::ItemInfo(info) => {
                #[cfg(test)]
                self.browser
                    .trace
                    .push(ViewCall::PatchItemInfo(info.clone()));
                self.file_browser.patch_item_info(&info);
            }
            BrowseMsg::AssetsCopied {
                name,
                section,
                path,
                report,
            } => self.library_audio_copied(&name, section, path, &report),
            BrowseMsg::PreviewTotal { path, frames } => {
                if let Some(active) = self.browser.preview.as_mut().filter(|a| a.path == path) {
                    active.total = frames;
                    active.opened = true;
                }
            }
            BrowseMsg::PreviewFailed { path, error } => {
                let name = path
                    .file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                self.report(format!("cannot preview {name}: {error}"));
                if self
                    .browser
                    .preview
                    .as_ref()
                    .is_some_and(|a| a.path == path && !a.opened)
                {
                    self.stop_preview();
                }
            }
            BrowseMsg::IndexScanned {
                roots,
                changed,
                offline,
                truncated,
            } => self.index_scanned(&roots, changed, offline, truncated),
            BrowseMsg::Done => self.browser.jobs = self.browser.jobs.saturating_sub(1),
        }
    }

    /// Selects the saved item the list was waiting for, once its row is there.
    fn select_pending(&mut self) {
        let Some(path) = self.browser.select_after.clone() else {
            return;
        };
        if self.file_browser.select_path(&path) {
            // A saved item is offered a name: the rename entry opens on its row.
            if self.browser.offer_name && self.file_browser.begin_rename(&path) {
                self.browser.focus_request = true;
            }
            #[cfg(test)]
            self.browser.trace.push(ViewCall::Select(path));
            self.browser.select_after = None;
        }
    }

    fn set_rows(&mut self, rows: Vec<FileRow>) {
        let mut rows = self.decorated(rows);
        let palette = &self.browser.palette;
        let show_hidden = self.browser.show_hidden_devices;
        rows.retain(|r| device_type_of(&r.path).is_none_or(|id| palette.offered(id, show_hidden)));
        // A patch browser aimed at a plugin lists the plugin's own presets first.
        let presets = self.plugin_preset_rows();
        rows.splice(0..0, presets);
        self.browser.shown_paths = rows.iter().map(|r| r.path.clone()).collect();
        self.view_rows(rows, false);
    }

    // ------------------------------------------------------------------ plugin presets

    /// The rows of the presets of the plugin the patch browser is aimed at (none for any other
    /// device or without a live plugin): virtual rows that [`BrowseAction::Load`] loads into
    /// the plugin as one undo step.
    fn plugin_preset_rows(&mut self) -> Vec<FileRow> {
        let Some(device) = self.patch_browse_device().cloned() else {
            return Vec::new();
        };
        self.plugin_presets(&device)
            .into_iter()
            .map(|p| FileRow {
                path: preset_uri(device.as_str(), &p.id),
                name: p.name,
                kind: FileKind::Preset,
                size: 0,
                info: None,
                item: Some(ItemInfo {
                    detail: p.group,
                    category: "PRESET".to_string(),
                    device_type: String::new(),
                }),
                favorite: false,
                tags: Vec::new(),
                author: String::new(),
                categories: Vec::new(),
            })
            .collect()
    }

    /// Lists only the presets of the plugin the patch browser is aimed at (it has no patch folder
    /// to show); false when there are none.
    pub(super) fn show_presets_only(&mut self) -> bool {
        if self.plugin_preset_rows().is_empty() {
            return false;
        }
        self.set_rows(Vec::new());
        true
    }

    /// Loads the preset a browser row stands for into its plugin. The patch browse that was
    /// aimed at the plugin is accepted first (a load is an undo step of its own) and aimed again
    /// afterwards, so the next preset can be picked.
    fn load_preset_row(&mut self, path: &std::path::Path) {
        let Some((device, preset)) = preset_of(path) else {
            return;
        };
        let (device, preset) = (
            atomik_model::DeviceKey(device.to_string()),
            preset.to_string(),
        );
        let browsing = self.browsing(&device);
        if browsing {
            self.commit_patch_browse();
        }
        let loaded = self.load_plugin_preset(&device, &preset);
        if browsing && loaded {
            self.begin_patch_browse(&device);
            // The list is rebuilt: the row that was loaded is selected again once it is there.
            self.browser.select_after = Some(path.to_path_buf());
            self.browser.offer_name = false;
        }
    }

    // ------------------------------------------------------------------ library

    fn valid_tag(&mut self, name: &str) -> Option<Tag> {
        match Tag::new(name) {
            Ok(tag) => Some(tag),
            Err(e) => {
                self.report(format!("invalid tag: {e}"));
                None
            }
        }
    }

    fn rename_tag(&mut self, from: &str, to: &str) {
        let Ok(from_tag) = Tag::new(from) else {
            return;
        };
        let Some(to_tag) = self.valid_tag(to) else {
            return;
        };
        let affected = self.tagged_shown(&from_tag);
        let plugins = self.plugins.user.rename_tag(&from_tag, &to_tag);
        if plugins {
            self.user_changed();
        }
        if !self.browser.db.rename_tag(&from_tag, &to_tag) && !plugins {
            return;
        }
        if self.file_browser.location() == Some(&Place::Tag(from.to_owned())) {
            // Follow the tag: the list shows it under its new name.
            self.file_browser
                .set_location(Place::Tag(to_tag.as_str().to_owned()));
        }
        self.library_changed(&affected);
    }

    /// Replaces the categories of `paths` with the comma-separated names in `text`. A name that
    /// is not a valid category stops the whole change and is reported.
    fn set_categories(&mut self, paths: &[PathBuf], text: &str) {
        let mut categories = Vec::new();
        for name in text.split(',').filter(|n| !n.trim().is_empty()) {
            match Tag::new(name) {
                Ok(tag) => categories.push(tag),
                Err(e) => {
                    self.report(format!("invalid category: {e}"));
                    return;
                }
            }
        }
        let mut changed = false;
        for path in paths {
            changed |= self.browser.db.set_categories(path, &categories);
        }
        if changed {
            self.library_changed(paths);
        }
    }

    fn rename_list(&mut self, from: &str, to: &str) {
        let Ok(from_tag) = Tag::new(from) else {
            return;
        };
        let Some(to_tag) = self.valid_tag(to) else {
            return;
        };
        if !self.browser.db.rename_list(&from_tag, &to_tag) {
            if from_tag != to_tag && self.browser.db.list(&to_tag).is_some() {
                self.report(format!(
                    "there is already a list called {}",
                    to_tag.as_str()
                ));
            }
            return;
        }
        let shown = matches!(
            self.file_browser.location(),
            Some(Place::List(name)) if Tag::new(name).is_ok_and(|t| t == from_tag)
        );
        if shown {
            self.file_browser
                .set_location(Place::List(to_tag.as_str().to_owned()));
        }
        self.library_changed(&[]);
    }

    /// The shown rows that carry `tag` now.
    fn tagged_shown(&self, tag: &Tag) -> Vec<PathBuf> {
        let mut keys: std::collections::BTreeSet<PathKey> =
            self.browser.db.tagged(tag).into_iter().collect();
        keys.extend(
            self.plugins
                .user
                .tagged(tag)
                .iter()
                .map(|id| PathKey::new(&atomik_library::device_uri(id))),
        );
        self.browser
            .shown_paths
            .iter()
            .filter(|p| keys.contains(&PathKey::new(p)))
            .cloned()
            .collect()
    }

    /// The database changed: save later, repaint the marks of `paths`, refresh Places and the
    /// list when it shows a collection.
    fn library_changed(&mut self, paths: &[PathBuf]) {
        self.browser.dirty = true;
        self.sync_device_favourites();
        self.browser.revision += 1;
        let marks: Vec<(PathBuf, bool, Vec<String>)> = paths
            .iter()
            .map(|p| {
                let mark = self.browser.db.mark(p);
                let mut tags: Vec<String> =
                    mark.tags.iter().map(|t| t.as_str().to_owned()).collect();
                if let Some(factory) = &self.browser.factory {
                    factory.merge(p, &mut tags, &mut Vec::new(), &mut String::new());
                }
                let mut favorite = mark.favorite;
                self.plugin_marks_of(p, &mut favorite, &mut tags);
                (p.clone(), favorite, tags)
            })
            .collect();
        if !marks.is_empty() {
            #[cfg(test)]
            self.browser.trace.push(ViewCall::PatchMarks(marks.clone()));
            self.file_browser.patch_marks(&marks);
            let meta: Vec<(PathBuf, String, Vec<String>)> = paths
                .iter()
                .map(|p| {
                    let mark = self.browser.db.mark(p);
                    let mut author = mark.author.clone();
                    let mut categories: Vec<String> = mark
                        .categories
                        .iter()
                        .map(|t| t.as_str().to_owned())
                        .collect();
                    if let Some(factory) = &self.browser.factory {
                        factory.merge(p, &mut Vec::new(), &mut categories, &mut author);
                    }
                    (p.clone(), author, categories)
                })
                .collect();
            #[cfg(test)]
            self.browser.trace.push(ViewCall::PatchMeta(meta.clone()));
            self.file_browser.patch_meta(&meta);
        }
        self.refresh_places();
        self.reshow_collection();
    }

    fn refresh_places(&mut self) {
        let db = &self.browser.db;
        let mut tags: Vec<(String, usize)> = db
            .all_tags()
            .into_iter()
            .map(|(tag, count)| (tag.as_str().to_owned(), count))
            .collect();
        // The tags of plugins count with the others (a tag matches whatever the case).
        for (name, count) in self.plugins.user.all_tags() {
            match tags
                .iter_mut()
                .find(|(t, _)| t.to_lowercase() == name.to_lowercase())
            {
                Some((_, n)) => *n += count,
                None => tags.push((name, count)),
            }
        }
        if !self.plugins.user.all_tags().is_empty() {
            tags.sort_by_key(|(t, _)| t.to_lowercase());
        }
        let places = PlacesData {
            favorites: db.favorites().len() + self.plugins.user.favourite_ids().count(),
            tags,
            lists: db
                .lists()
                .iter()
                .map(|l| (l.name().as_str().to_owned(), l.paths().len()))
                .collect(),
            factory: self
                .browser
                .factory
                .as_ref()
                .map(|f| f.sections().to_vec())
                .unwrap_or_default(),
            bookmarks: db.places().to_vec(),
            roots: self.browser.roots.clone(),
        };
        #[cfg(test)]
        self.browser.trace.push(ViewCall::SetPlaces(places.clone()));
        self.file_browser.set_places(places);
    }

    fn hand_over_snapshot(&mut self) {
        self.browser.dirty = false;
        // An encoding failure must never reach the file: an empty snapshot would erase the
        // library. The file on disk stays as it was and the user is told.
        match self.browser.db.to_json() {
            Ok(json) => {
                if let Some(saver) = self.browser.saver() {
                    saver.save(json);
                }
            }
            Err(e) => self.report(format!("the library file was not saved: {e}")),
        }
    }

    // ------------------------------------------------------------------ preview

    /// Sets the level browser previews play at, in dB (clamped to the control's range and
    /// rounded to a whole dB), and shows it on the browser's control. It applies to the next
    /// preview of every kind: audio files, patches and clips.
    pub fn set_preview_db(&mut self, db: f32) {
        self.file_browser.set_preview_db(db);
        self.preview_db = self.file_browser.preview_db();
    }

    /// The level browser previews play at, in dB.
    pub fn preview_db(&self) -> f32 {
        self.preview_db
    }

    /// The linear gain a preview starts with: the preview level.
    pub(super) fn preview_gain(&self) -> f32 {
        10f32.powf(self.preview_db / 20.0)
    }

    /// Starts a preview: the stream reaches the engine now, the decoder thread fills it.
    fn start_preview(&mut self, path: PathBuf) {
        self.stop_clip_preview();
        self.forget_patch_preview();
        let (feed, stream) = preview_channel();
        let monitor = stream.monitor();
        if let Err(e) = self.sink.preview_start(stream, self.preview_gain()) {
            self.report(format!("preview: {e}"));
            return;
        }
        if self.browser.workers().preview(PreviewJob {
            path: path.clone(),
            feed,
        }) {
            self.browser.jobs += 1;
        }
        self.view_preview(Some(path.clone()), 0.0);
        self.browser.preview = Some(ActivePreview {
            path,
            monitor,
            total: None,
            opened: false,
        });
    }

    /// Shows `path` as the file the preview voice plays: a stream the app fed itself (a library
    /// clip rendered by the built-in voice), `frames` long.
    pub(super) fn adopt_preview(&mut self, path: PathBuf, monitor: PreviewMonitor, frames: u64) {
        self.view_preview(Some(path.clone()), 0.0);
        self.browser.preview = Some(ActivePreview {
            path,
            monitor,
            total: Some(frames),
            opened: true,
        });
    }

    pub(super) fn stop_preview(&mut self) {
        self.stop_clip_preview();
        self.forget_patch_preview();
        self.drop_live_follow();
        if self.browser.preview.take().is_some() || self.sink.preview_active() {
            let _ = self.sink.preview_stop();
        }
        self.view_preview(None, 0.0);
    }

    fn preview_progress(&mut self) {
        let Some(active) = &self.browser.preview else {
            return;
        };
        if active.monitor.is_done() || active.monitor.is_abandoned() {
            self.browser.preview = None;
            self.view_preview(None, 0.0);
            return;
        }
        #[allow(clippy::cast_precision_loss)] // a progress fraction needs no exactness
        let progress = match active.total {
            Some(total) if total > 0 => active.monitor.frames_played() as f32 / total as f32,
            _ => 0.0,
        };
        let path = active.path.clone();
        self.view_preview(Some(path), progress);
    }

    // ------------------------------------------------------------------ test support

    /// The monitor of the active preview.
    #[cfg(test)]
    pub(crate) fn preview_monitor(&self) -> Option<PreviewMonitor> {
        self.browser.preview.as_ref().map(|a| a.monitor.clone())
    }

    /// The path being previewed.
    #[cfg(test)]
    pub(crate) fn preview_path(&self) -> Option<&std::path::Path> {
        self.browser.preview.as_ref().map(|a| a.path.as_path())
    }

    /// What the library database and the factory manifest say about the item `path`: the
    /// favourite flag, tags, categories and author (the user's own marks first, then the
    /// factory's for an item of the factory folder).
    pub(crate) fn item_marks(&self, path: &Path) -> (bool, Vec<String>, Vec<String>, String) {
        let mark = self.browser.db.mark(path);
        let mut tags: Vec<String> = mark.tags.iter().map(|t| t.as_str().to_owned()).collect();
        let mut categories: Vec<String> = mark
            .categories
            .iter()
            .map(|t| t.as_str().to_owned())
            .collect();
        let mut author = mark.author;
        if let Some(factory) = &self.browser.factory
            && factory.contains(path)
        {
            factory.merge(path, &mut tags, &mut categories, &mut author);
        }
        (mark.favorite, tags, categories, author)
    }

    /// Library files the saver thread has written.
    #[cfg(test)]
    pub(crate) fn library_writes(&self) -> u64 {
        self.browser.saver.as_ref().map_or(0, LibrarySaver::writes)
    }

    /// The database (tests).
    #[cfg(test)]
    pub(crate) fn library_db(&self) -> &LibraryDb {
        &self.browser.db
    }
}
