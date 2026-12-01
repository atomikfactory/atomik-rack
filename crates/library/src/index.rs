//! The persistent browser index: a remembered list of the files below the user's library
//! folders and locations, so the browser can search all of them at once without walking the
//! disks again.
//!
//! Pure data, like the rest of this crate: no threads, no disk access, no clock. The app's
//! index worker walks the folders and hands each walk to [`BrowserIndex::apply_listing`] as a
//! list of [`Found`] files; the index keeps what did not change (by size and modification
//! time, so its header data is not read again), forgets what is gone and reports what is new
//! or changed so the worker can read those headers ([`BrowserIndex::set_meta`]). The whole
//! index is saved as deterministic JSON (version 1).
//!
//! The index is bounded: [`MAX_ENTRIES`] files, and [`MAX_WAVES`] of them carry a cached
//! waveform picture (the oldest is dropped for a new one). A location that is not reachable
//! (an unplugged drive) is not walked, so its entries stay until the drive is back; they are
//! flagged in [`BrowserIndex::roots`].

use crate::{AudioInfo, FileKind, FileRow, PathKey, Query};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The version written to the index file.
pub const INDEX_VERSION: u32 = 1;
/// The most files the index holds; a walk that finds more is cut short.
pub const MAX_ENTRIES: usize = 250_000;
/// The most waveform pictures the index keeps.
pub const MAX_WAVES: usize = 600;
/// Columns of a cached waveform picture.
pub const WAVE_COLUMNS: usize = 256;
/// The most locations the index follows.
pub const MAX_ROOTS: usize = 64;

/// Why an index file could not be read.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum IndexError {
    /// Not valid JSON or not the expected shape.
    #[error("the browser index is damaged: {0}")]
    Corrupt(String),
    /// Written by a newer version of the app.
    #[error("the browser index has version {0}, newer than this app supports")]
    NewerVersion(u32),
}

/// A file a walk found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Absolute path.
    pub path: PathBuf,
    /// What the file is (never a folder).
    pub kind: FileKind,
    /// Size in bytes.
    pub size: u64,
    /// Modification time, seconds since the epoch (0 when unknown).
    pub mtime: u64,
}

/// What [`BrowserIndex::apply_listing`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    /// Files new to the index.
    pub added: Vec<PathBuf>,
    /// Files whose size or time changed (their header data was dropped).
    pub changed: Vec<PathBuf>,
    /// Files that are gone.
    pub removed: usize,
    /// The walk found more files than the index may hold: the rest was left out.
    pub truncated: bool,
}

impl Diff {
    /// Whether the index changed at all.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed == 0
    }

    /// The files whose headers should be read.
    pub fn needs_probe(&self) -> impl Iterator<Item = &PathBuf> {
        self.added.iter().chain(&self.changed)
    }
}

/// One followed location.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexRoot {
    /// The folder.
    pub path: PathBuf,
    /// Whether the last walk could reach it (false: an unplugged drive, a moved folder; its
    /// files are kept).
    pub online: bool,
    /// How many files of the index lie below it, after the last walk.
    pub files: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    kind: FileKind,
    size: u64,
    mtime: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    info: Option<AudioInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tempo: Option<f64>,
    /// The waveform picture as hex: a low and a high byte (signed, 127 is full scale) per
    /// column.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wave: Option<String>,
    /// When the picture was made (the index's own counter; the oldest goes first).
    #[serde(default, skip_serializing_if = "is_zero")]
    wave_stamp: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize)]
struct Disk {
    version: u32,
    #[serde(default)]
    stamp: u64,
    #[serde(default)]
    roots: Vec<IndexRoot>,
    #[serde(default)]
    entries: Vec<Entry>,
}

/// The remembered files of the followed locations.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrowserIndex {
    roots: Vec<IndexRoot>,
    entries: BTreeMap<PathKey, Entry>,
    /// Counts the waveform pictures made.
    stamp: u64,
}

impl BrowserIndex {
    /// An empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads the saved index.
    ///
    /// # Errors
    /// The text is not an index, or is of a newer version.
    pub fn from_json(text: &str) -> Result<Self, IndexError> {
        let probe: serde_json::Value =
            serde_json::from_str(text).map_err(|e| IndexError::Corrupt(e.to_string()))?;
        let version = probe
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| IndexError::Corrupt("no version".into()))?;
        if version > u64::from(INDEX_VERSION) {
            return Err(IndexError::NewerVersion(
                u32::try_from(version).unwrap_or(u32::MAX),
            ));
        }
        let disk: Disk =
            serde_json::from_value(probe).map_err(|e| IndexError::Corrupt(e.to_string()))?;
        let mut index = Self {
            roots: disk.roots.into_iter().take(MAX_ROOTS).collect(),
            entries: BTreeMap::new(),
            stamp: disk.stamp,
        };
        for entry in disk.entries.into_iter().take(MAX_ENTRIES) {
            index.entries.insert(PathKey::new(&entry.path), entry);
        }
        Ok(index)
    }

    /// The index as JSON text (deterministic: entries in path order).
    ///
    /// # Errors
    /// The text could not be made; nothing should be written then.
    pub fn to_json(&self) -> Result<String, IndexError> {
        let disk = Disk {
            version: INDEX_VERSION,
            stamp: self.stamp,
            roots: self.roots.clone(),
            entries: self.entries.values().cloned().collect(),
        };
        serde_json::to_string(&disk).map_err(|e| IndexError::Corrupt(e.to_string()))
    }

    /// The followed locations.
    pub fn roots(&self) -> &[IndexRoot] {
        &self.roots
    }

    /// How many files the index holds.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the index holds no file.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Makes `roots` the followed locations (duplicates and the ones beyond [`MAX_ROOTS`] are
    /// left out). The files of a location that is no longer followed are forgotten; the new
    /// ones are empty until walked. Returns how many files were forgotten.
    pub fn set_roots(&mut self, roots: &[PathBuf]) -> usize {
        let mut next: Vec<IndexRoot> = Vec::new();
        for path in roots {
            if next.len() < MAX_ROOTS && !next.iter().any(|r| same(&r.path, path)) {
                let old = self.roots.iter().find(|r| same(&r.path, path));
                next.push(old.cloned().unwrap_or_else(|| IndexRoot {
                    path: path.clone(),
                    online: true,
                    files: 0,
                }));
            }
        }
        self.roots = next;
        let before = self.entries.len();
        let roots = &self.roots;
        self.entries
            .retain(|_, e| roots.iter().any(|r| e.path.starts_with(&r.path)));
        self.count_files();
        before - self.entries.len()
    }

    /// Notes that `root` could not be reached: its files stay.
    pub fn mark_offline(&mut self, root: &Path) {
        if let Some(r) = self.roots.iter_mut().find(|r| same(&r.path, root)) {
            r.online = false;
        }
    }

    /// Merges the files a walk of `root` found: what is the same stays (with its header data
    /// and picture), what is new or changed is reported, what is no longer there is forgotten.
    /// The root is marked reachable. A file below another followed location is left to that
    /// location's own walk.
    pub fn apply_listing(&mut self, root: &Path, found: &[Found]) -> Diff {
        let mut diff = Diff::default();
        let nested: Vec<PathBuf> = self
            .roots
            .iter()
            .filter(|r| r.path != root && r.path.starts_with(root))
            .map(|r| r.path.clone())
            .collect();
        let mut seen: std::collections::BTreeSet<PathKey> = std::collections::BTreeSet::new();
        for file in found {
            let key = PathKey::new(&file.path);
            seen.insert(key.clone());
            match self.entries.get_mut(&key) {
                Some(entry) if entry.size == file.size && entry.mtime == file.mtime => {
                    entry.kind = file.kind;
                }
                Some(entry) => {
                    *entry = fresh(file);
                    diff.changed.push(file.path.clone());
                }
                None => {
                    if self.entries.len() >= MAX_ENTRIES {
                        diff.truncated = true;
                        continue;
                    }
                    self.entries.insert(key, fresh(file));
                    diff.added.push(file.path.clone());
                }
            }
        }
        let gone: Vec<PathKey> = self
            .entries
            .iter()
            .filter(|(key, e)| {
                e.path.starts_with(root)
                    && !seen.contains(*key)
                    && !nested.iter().any(|n| e.path.starts_with(n))
            })
            .map(|(key, _)| key.clone())
            .collect();
        diff.removed = gone.len();
        for key in gone {
            self.entries.remove(&key);
        }
        if let Some(r) = self.roots.iter_mut().find(|r| same(&r.path, root)) {
            r.online = true;
        }
        self.count_files();
        diff
    }

    /// Forgets one file (it was deleted or moved).
    pub fn remove(&mut self, path: &Path) -> bool {
        let gone = self.entries.remove(&PathKey::new(path)).is_some();
        if gone {
            self.count_files();
        }
        gone
    }

    /// Records what the header of `path` says (an audio file's stream and a loop's tempo).
    /// False when the file is not in the index.
    pub fn set_meta(&mut self, path: &Path, info: Option<AudioInfo>, tempo: Option<f64>) -> bool {
        match self.entries.get_mut(&PathKey::new(path)) {
            Some(e) => {
                e.info = info;
                e.tempo = tempo.filter(|t| t.is_finite() && *t > 0.0);
                true
            }
            None => false,
        }
    }

    /// The tempo a file states, if the index knows it.
    pub fn tempo(&self, path: &Path) -> Option<f64> {
        self.entries.get(&PathKey::new(path))?.tempo
    }

    /// Whether `path` is in the index.
    pub fn contains(&self, path: &Path) -> bool {
        self.entries.contains_key(&PathKey::new(path))
    }

    /// The size and time the index knows `path` at.
    pub fn stat(&self, path: &Path) -> Option<(u64, u64)> {
        self.entries
            .get(&PathKey::new(path))
            .map(|e| (e.size, e.mtime))
    }

    /// Every file as a browser row, in path order.
    pub fn rows(&self) -> impl Iterator<Item = FileRow> + '_ {
        self.entries.values().map(row_of)
    }

    /// `count` rows in path order, starting at the `from`-th (a page of [`Self::rows`], for a
    /// listing that is streamed in batches).
    pub fn rows_page(&self, from: usize, count: usize) -> Vec<FileRow> {
        self.entries
            .values()
            .skip(from)
            .take(count)
            .map(row_of)
            .collect()
    }

    /// The rows that match `query` (and are of a kind a row can be), at most `limit`.
    pub fn search(&self, query: &Query, limit: usize) -> Vec<FileRow> {
        self.entries
            .values()
            .map(row_of)
            .filter(|row| query.matches(row))
            .take(limit)
            .collect()
    }

    /// The cached waveform picture of `path` when the file is still as it was when the picture
    /// was made (`size` and `mtime` are the file's now).
    pub fn wave(&self, path: &Path, size: u64, mtime: u64) -> Option<Vec<[f32; 2]>> {
        let e = self.entries.get(&PathKey::new(path))?;
        if e.size != size || e.mtime != mtime {
            return None;
        }
        decode_wave(e.wave.as_deref()?)
    }

    /// Whether `path` has a cached picture.
    pub fn has_wave(&self, path: &Path) -> bool {
        self.entries
            .get(&PathKey::new(path))
            .is_some_and(|e| e.wave.is_some())
    }

    /// Keeps a waveform picture (low and high value of each equal part of the file, from -1
    /// to 1) for `path`, cut down to [`WAVE_COLUMNS`] columns. The oldest picture goes when
    /// there are [`MAX_WAVES`]. False when the file is not in the index or the picture is empty.
    pub fn set_wave(&mut self, path: &Path, peaks: &[[f32; 2]]) -> bool {
        if peaks.is_empty() || !self.contains(path) {
            return false;
        }
        self.stamp += 1;
        let stamp = self.stamp;
        let wave = encode_wave(&shrink(peaks, WAVE_COLUMNS));
        if let Some(e) = self.entries.get_mut(&PathKey::new(path)) {
            e.wave = Some(wave);
            e.wave_stamp = stamp;
        }
        let mut held: Vec<(u64, PathKey)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.wave.is_some())
            .map(|(k, e)| (e.wave_stamp, k.clone()))
            .collect();
        if held.len() > MAX_WAVES {
            held.sort();
            for (_, key) in held.into_iter().take(self.wave_count() - MAX_WAVES) {
                if let Some(e) = self.entries.get_mut(&key) {
                    e.wave = None;
                    e.wave_stamp = 0;
                }
            }
        }
        true
    }

    /// How many waveform pictures are cached.
    pub fn wave_count(&self) -> usize {
        self.entries.values().filter(|e| e.wave.is_some()).count()
    }

    fn count_files(&mut self) {
        for root in &mut self.roots {
            root.files = self
                .entries
                .values()
                .filter(|e| e.path.starts_with(&root.path))
                .count();
        }
    }
}

fn same(a: &Path, b: &Path) -> bool {
    PathKey::new(a) == PathKey::new(b)
}

fn fresh(file: &Found) -> Entry {
    Entry {
        path: file.path.clone(),
        kind: file.kind,
        size: file.size,
        mtime: file.mtime,
        info: None,
        tempo: None,
        wave: None,
        wave_stamp: 0,
    }
}

fn row_of(e: &Entry) -> FileRow {
    FileRow {
        path: e.path.clone(),
        name: e
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        kind: e.kind,
        size: e.size,
        info: e.info,
        item: None,
        favorite: false,
        tags: Vec::new(),
        author: String::new(),
        categories: Vec::new(),
    }
}

/// `peaks` cut down to at most `columns` columns, each the extremes of the columns it covers.
fn shrink(peaks: &[[f32; 2]], columns: usize) -> Vec<[f32; 2]> {
    if peaks.len() <= columns {
        return peaks.to_vec();
    }
    (0..columns)
        .map(|c| {
            let from = c * peaks.len() / columns;
            let to = ((c + 1) * peaks.len() / columns).max(from + 1);
            peaks[from..to.min(peaks.len())]
                .iter()
                .fold([f32::MAX, f32::MIN], |a, p| {
                    [a[0].min(p[0]), a[1].max(p[1])]
                })
        })
        .collect()
}

fn to_byte(v: f32) -> u8 {
    let q = (v.clamp(-1.0, 1.0) * 127.0).round() as i8;
    q as u8
}

fn from_byte(b: u8) -> f32 {
    f32::from(b as i8) / 127.0
}

fn encode_wave(peaks: &[[f32; 2]]) -> String {
    let mut out = String::with_capacity(peaks.len() * 4);
    for p in peaks {
        for v in p {
            out.push_str(&format!("{:02x}", to_byte(*v)));
        }
    }
    out
}

fn decode_wave(text: &str) -> Option<Vec<[f32; 2]>> {
    if text.is_empty() || !text.len().is_multiple_of(4) || !text.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&text[i..i + 2], 16).ok().map(from_byte);
    (0..text.len() / 4)
        .map(|c| Some([byte(c * 4)?, byte(c * 4 + 2)?]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioFormat, classify};

    fn found(path: &str, size: u64, mtime: u64) -> Found {
        let path = PathBuf::from(path);
        Found {
            kind: classify(&path, false).unwrap_or(FileKind::Audio(AudioFormat::Wav)),
            path,
            size,
            mtime,
        }
    }

    fn index_with(root: &str, files: &[Found]) -> BrowserIndex {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from(root)]);
        index.apply_listing(Path::new(root), files);
        index
    }

    #[test]
    fn a_first_walk_adds_every_file() {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from("/lib")]);
        let diff = index.apply_listing(
            Path::new("/lib"),
            &[found("/lib/a.wav", 10, 1), found("/lib/b.mid", 20, 2)],
        );
        assert_eq!(diff.added.len(), 2);
        assert!(diff.changed.is_empty() && diff.removed == 0 && !diff.truncated);
        assert_eq!(index.len(), 2);
        assert_eq!(index.roots()[0].files, 2);
    }

    #[test]
    fn a_second_walk_of_the_same_files_changes_nothing_and_keeps_the_headers() {
        let files = [found("/lib/a.wav", 10, 1)];
        let mut index = index_with("/lib", &files);
        let info = AudioInfo {
            sample_rate: 48_000,
            channels: 2,
            frames: Some(48_000),
        };
        assert!(index.set_meta(Path::new("/lib/a.wav"), Some(info), Some(120.0)));
        let diff = index.apply_listing(Path::new("/lib"), &files);
        assert!(diff.is_empty());
        assert_eq!(index.tempo(Path::new("/lib/a.wav")), Some(120.0));
        assert_eq!(index.rows().next().unwrap().info, Some(info));
    }

    #[test]
    fn a_changed_file_loses_its_header_and_is_reported() {
        let mut index = index_with("/lib", &[found("/lib/a.wav", 10, 1)]);
        index.set_meta(Path::new("/lib/a.wav"), None, Some(90.0));
        let diff = index.apply_listing(Path::new("/lib"), &[found("/lib/a.wav", 11, 1)]);
        assert_eq!(diff.changed, vec![PathBuf::from("/lib/a.wav")]);
        assert_eq!(index.tempo(Path::new("/lib/a.wav")), None);
        let diff = index.apply_listing(Path::new("/lib"), &[found("/lib/a.wav", 11, 5)]);
        assert_eq!(diff.changed.len(), 1, "a new time counts too");
    }

    #[test]
    fn removed_and_renamed_files_are_forgotten() {
        let mut index = index_with(
            "/lib",
            &[found("/lib/a.wav", 10, 1), found("/lib/b.wav", 10, 1)],
        );
        let diff = index.apply_listing(
            Path::new("/lib"),
            &[found("/lib/a.wav", 10, 1), found("/lib/c.wav", 10, 1)],
        );
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.added, vec![PathBuf::from("/lib/c.wav")]);
        assert!(!index.contains(Path::new("/lib/b.wav")));
        assert!(index.remove(Path::new("/lib/c.wav")));
        assert!(!index.remove(Path::new("/lib/c.wav")));
        assert_eq!(index.roots()[0].files, 1);
    }

    #[test]
    fn a_missing_root_keeps_its_files_and_is_flagged() {
        let mut index = index_with("/drive", &[found("/drive/a.wav", 10, 1)]);
        index.mark_offline(Path::new("/drive"));
        assert!(!index.roots()[0].online);
        assert_eq!(index.len(), 1);
        assert_eq!(index.rows().count(), 1);
        index.apply_listing(Path::new("/drive"), &[found("/drive/a.wav", 10, 1)]);
        assert!(index.roots()[0].online);
    }

    #[test]
    fn dropping_a_root_forgets_only_its_files() {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from("/a"), PathBuf::from("/b")]);
        index.apply_listing(Path::new("/a"), &[found("/a/x.wav", 1, 1)]);
        index.apply_listing(Path::new("/b"), &[found("/b/y.wav", 1, 1)]);
        assert_eq!(
            index.set_roots(&[PathBuf::from("/b"), PathBuf::from("/b")]),
            1
        );
        assert_eq!(index.roots().len(), 1, "a duplicate is one location");
        assert!(index.contains(Path::new("/b/y.wav")));
        assert!(!index.contains(Path::new("/a/x.wav")));
    }

    #[test]
    fn a_walk_of_an_outer_root_leaves_the_inner_roots_files_alone() {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from("/m"), PathBuf::from("/m/inner")]);
        index.apply_listing(Path::new("/m/inner"), &[found("/m/inner/k.wav", 1, 1)]);
        let diff = index.apply_listing(Path::new("/m"), &[found("/m/a.wav", 1, 1)]);
        assert_eq!(diff.removed, 0);
        assert!(index.contains(Path::new("/m/inner/k.wav")));
    }

    #[test]
    fn the_index_is_bounded() {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from("/big")]);
        let files: Vec<Found> = (0..MAX_ENTRIES + 5)
            .map(|i| found(&format!("/big/{i}.wav"), 1, 1))
            .collect();
        let diff = index.apply_listing(Path::new("/big"), &files);
        assert_eq!(index.len(), MAX_ENTRIES);
        assert!(diff.truncated);
    }

    #[test]
    fn the_index_round_trips_through_json() {
        let mut index = index_with(
            "/lib",
            &[found("/lib/a.wav", 10, 1), found("/lib/b.mid", 20, 2)],
        );
        index.set_meta(
            Path::new("/lib/a.wav"),
            Some(AudioInfo {
                sample_rate: 44_100,
                channels: 1,
                frames: None,
            }),
            Some(128.0),
        );
        index.set_wave(Path::new("/lib/a.wav"), &[[-0.5, 0.5], [-1.0, 1.0]]);
        let text = index.to_json().unwrap();
        assert_eq!(text, index.to_json().unwrap(), "deterministic");
        let back = BrowserIndex::from_json(&text).unwrap();
        assert_eq!(back, index);
        assert!(text.contains("\"version\":1"));
    }

    #[test]
    fn damaged_and_newer_files_are_told_apart() {
        assert!(matches!(
            BrowserIndex::from_json("{nope"),
            Err(IndexError::Corrupt(_))
        ));
        assert!(matches!(
            BrowserIndex::from_json("{}"),
            Err(IndexError::Corrupt(_))
        ));
        assert_eq!(
            BrowserIndex::from_json(r#"{"version": 9}"#),
            Err(IndexError::NewerVersion(9))
        );
        assert!(
            BrowserIndex::from_json(r#"{"version": 1}"#)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn search_filters_the_rows_with_the_browsers_query() {
        let mut index = BrowserIndex::new();
        index.set_roots(&[PathBuf::from("/lib")]);
        index.apply_listing(
            Path::new("/lib"),
            &[
                found("/lib/kick.wav", 1, 1),
                found("/lib/snare.wav", 1, 1),
                found("/lib/song.mid", 1, 1),
            ],
        );
        let names = |q: &str| -> Vec<String> {
            index
                .search(&Query::parse(q), 100)
                .into_iter()
                .map(|r| r.name)
                .collect()
        };
        assert_eq!(names("kick"), ["kick.wav"]);
        assert_eq!(names("kind:midi"), ["song.mid"]);
        assert_eq!(names("kind:audio").len(), 2);
        assert_eq!(names("").len(), 3);
        assert!(names("nothing").is_empty());
        assert_eq!(index.search(&Query::parse(""), 2).len(), 2, "the limit");
        let page = index.rows_page(1, 5);
        assert_eq!(page.len(), 2, "a page stops at the end");
        assert_eq!(page[0].name, "snare.wav");
        assert!(index.rows_page(9, 5).is_empty());
    }

    #[test]
    fn a_waveform_is_cut_down_kept_and_checked_against_the_file() {
        let mut index = index_with("/lib", &[found("/lib/a.wav", 10, 1)]);
        let peaks: Vec<[f32; 2]> = (0..1_024)
            .map(|i| if i == 500 { [-1.0, 0.9] } else { [-0.1, 0.1] })
            .collect();
        assert!(index.set_wave(Path::new("/lib/a.wav"), &peaks));
        let wave = index.wave(Path::new("/lib/a.wav"), 10, 1).unwrap();
        assert_eq!(wave.len(), WAVE_COLUMNS);
        assert!(
            (wave[125][0] + 1.0).abs() < 0.01,
            "extremes survive the cut"
        );
        assert!((wave[0][1] - 0.1).abs() < 0.01);
        assert!(index.wave(Path::new("/lib/a.wav"), 11, 1).is_none(), "size");
        assert!(index.wave(Path::new("/lib/a.wav"), 10, 2).is_none(), "time");
        assert!(!index.set_wave(Path::new("/lib/none.wav"), &peaks));
        assert!(!index.set_wave(Path::new("/lib/a.wav"), &[]));
        // A changed file loses its picture.
        index.apply_listing(Path::new("/lib"), &[found("/lib/a.wav", 12, 1)]);
        assert!(!index.has_wave(Path::new("/lib/a.wav")));
    }

    #[test]
    fn the_waveform_cache_drops_the_oldest_picture() {
        let files: Vec<Found> = (0..MAX_WAVES + 3)
            .map(|i| found(&format!("/lib/{i}.wav"), 1, 1))
            .collect();
        let mut index = index_with("/lib", &files);
        for f in &files {
            index.set_wave(&f.path, &[[-0.5, 0.5]]);
        }
        assert_eq!(index.wave_count(), MAX_WAVES);
        assert!(!index.has_wave(Path::new("/lib/0.wav")));
        assert!(index.has_wave(Path::new("/lib/602.wav")));
    }
}
