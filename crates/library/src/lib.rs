//! Atomik Rack file library: the data behind the file browser.
//!
//! Pure and headless: no threads, no disk access, no clock. The app lists folders and probes
//! files on its workers and hands the results here as [`FileRow`]s; the UI filters them with
//! [`Query`] and orders them with [`sort_rows`]; tags, favourites and bookmarked places live in
//! a [`LibraryDb`] that the app saves as JSON.
//!
//! # Pieces
//!
//! - [`classify`] / [`FileKind`] / [`AudioFormat`]: which directory entries become rows.
//! - [`LibrarySection`] / [`ItemInfo`] / [`device_uri`] / [`unique_name`]: the library item kinds,
//!   sections, virtual device paths and file naming.
//! - [`PathKey`]: the normalised path used as the database key (lexical, never touches disk).
//! - [`Tag`]: a validated, case-insensitive tag name.
//! - [`LibraryDb`]: favourites, tags, authors, categories, named favourite lists and bookmarked
//!   places, saved as deterministic JSON (version 2; version 1 files migrate on load).
//! - [`Query`]: the search field language (`words`, `#tag`, `fav`, `kind:`, `cat:`, `author:`,
//!   `in:`), allocation-free per row.
//! - [`natural_cmp`] / [`sort_rows`]: natural, total, deterministic ordering of rows.
//!
//! Collections are ordered (`BTreeMap`), so output never depends on hash order.
//!
//! The public signatures in this crate are a contract shared by `atomik-audio-file`,
//! `atomik-ui` and `atomik-app` (see the file browser plan); change them only deliberately.

mod db;
mod index;
mod item;
mod palette;
mod path_key;
mod query;
mod row;
mod sort;
mod tag;

pub use db::{LIBRARY_VERSION, LibraryDb, LibraryError, MAX_AUTHOR_CHARS, Mark, NamedList};
pub use index::{
    BrowserIndex, Diff, Found, INDEX_VERSION, IndexError, IndexRoot, MAX_ENTRIES, MAX_ROOTS,
    MAX_WAVES, WAVE_COLUMNS,
};
pub use item::{
    CLIP_EXT, CONTAINER_EXT, DEVICE_URI_PREFIX, ItemInfo, LibrarySection, PATCH_EXT, PROJECT_EXT,
    device_type_of, device_uri, preset_of, preset_uri, unique_name,
};
pub use palette::{DevicePalette, MAX_HIDDEN, PALETTE_VERSION, PaletteError};
pub use path_key::PathKey;
pub use query::Query;
pub use row::{
    AudioFormat, AudioInfo, FileKind, FileRow, MIDI_EXTENSIONS, TAB_EXTENSIONS, classify,
};
pub use sort::{SortKey, natural_cmp, sort_rows};
pub use tag::{MAX_TAG_CHARS, Tag, TagError};
