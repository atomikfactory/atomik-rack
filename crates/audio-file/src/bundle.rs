//! The project folder bundle: `Audio/<sha256>.wav` (32-bit float) plus cached
//! waveform peaks in `Audio/.peaks/<sha256>.peaks`. Assets are immutable and named by the
//! content hash of their decoded samples, so importing the same audio twice stores it once.
//! Two more folders hold files named by the hash of their bytes: `Ara/` (the plugin archives of ARA
//! edits) and `PluginState/` (plugin states too large for the project text, project format 48).
//!
//! Every file is written to a temporary file in the same directory (`<name>.tmp~`), flushed,
//! fsynced and renamed into place, so a crash never leaves a partial file under a real name.
//! A temporary file a crash did leave is removed by [`Bundle::remove_orphans`].

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::data::AudioData;
use crate::decode::{ImportLimits, decode_file_for_import};
use crate::error::{AudioFileError, Result};
use crate::hash::{ContentHasher, bytes_hash, content_hash};
use crate::peaks::{PeakBuilder, PeakPyramid};
use crate::resample::resample_owned;
use crate::wav::{WavStreamReader, read_wav_f32, write_wav_f32, write_wav_f32_blocks};

const AUDIO_DIR: &str = "Audio";
const PEAKS_DIR: &str = ".peaks";
const ARA_DIR: &str = "Ara";
const STATE_DIR: &str = "PluginState";
const TEMP_SUFFIX: &str = ".tmp~";
/// File name returned by [`Bundle::asset_path`] for a malformed hash (never exists).
const INVALID_NAME: &str = "_invalid-hash.wav";
/// Frames a block-wise store holds per channel at a time.
const STORE_BLOCK_FRAMES: usize = 8192;

/// Largest blob (a plugin's archive) the bundle stores or reads, in bytes.
pub const MAX_BLOB_BYTES: u64 = 256 * 1024 * 1024;

/// Largest plugin state file the bundle stores or reads, in bytes (the model's per-plugin cap).
pub const MAX_STATE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// What the model stores about an asset in the sample pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetInfo {
    /// Lowercase SHA-256 hex of the stored (converted) audio; the asset id.
    pub hash: String,
    /// Channel count.
    pub channels: u16,
    /// Sample rate of the stored audio in Hz.
    pub sample_rate: u32,
    /// Length in frames.
    pub frames: u64,
    /// Display name: the imported file's name, or the name given to a recording.
    pub original_name: String,
    /// Samples of the imported file that were NaN or infinite and were stored as silence (zero
    /// for a sound file and for a recording).
    pub replaced_samples: u64,
}

/// True for 64 lowercase hex digits, the only form accepted as an asset id.
pub fn is_valid_hash(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn check_hash(hash: &str) -> Result<()> {
    if is_valid_hash(hash) {
        Ok(())
    } else {
        Err(AudioFileError::InvalidData(format!(
            "malformed asset hash {hash:?}"
        )))
    }
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(TEMP_SUFFIX);
    path.with_file_name(name)
}

/// Runs `write` against a temporary sibling of `path`, fsyncs it and renames it over `path`.
/// On any failure the temporary file is removed and `path` is left as it was.
pub(crate) fn write_atomic(path: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let tmp = temp_path(path);
    let result = (|| {
        write(&tmp)?;
        OpenOptions::new().write(true).open(&tmp)?.sync_all()?;
        fs::rename(&tmp, path)?;
        sync_parent_dir(path);
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Makes the rename durable on Unix (best effort; directories cannot be opened on Windows).
#[cfg(unix)]
fn sync_parent_dir(path: &Path) {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty())
        && let Ok(f) = fs::File::open(dir)
    {
        let _ = f.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) {}

/// Writes `contents` to `path` atomically: temp file in the same directory, flush, fsync, then
/// rename over the target. The old file survives any failure; no partial file is ever visible.
pub fn save_text_atomic(path: &Path, contents: &str) -> Result<()> {
    write_atomic(path, |tmp| {
        fs::write(tmp, contents.as_bytes())?;
        Ok(())
    })
}

/// What [`Bundle::collect_from`] did, each list sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectReport {
    /// Assets copied into the bundle.
    pub copied: Vec<String>,
    /// Assets the bundle already held.
    pub present: Vec<String>,
    /// Assets no source held either.
    pub missing: Vec<String>,
    /// Bytes of the files copied.
    pub bytes: u64,
    /// The collection was cancelled before it finished: `copied` is what was done, and the
    /// assets after it were not looked at.
    pub cancelled: bool,
}

/// What [`Bundle::plan_collect`] found: what a collection would do, without writing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectPlan {
    /// Assets that would be copied, with the size of each file, sorted by hash.
    pub to_copy: Vec<(String, u64)>,
    /// Assets the bundle already holds.
    pub present: Vec<String>,
    /// Assets no source holds.
    pub missing: Vec<String>,
}

impl CollectPlan {
    /// The bytes a collection would copy.
    pub fn bytes(&self) -> u64 {
        self.to_copy.iter().map(|(_, n)| n).sum()
    }
}

/// A look at a running collection from another thread: cancel it, and see how far it is. A
/// collection that does not need either uses [`Bundle::collect_from`].
#[derive(Debug, Default)]
pub struct CollectProgress {
    cancel: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
}

impl CollectProgress {
    /// A fresh progress: not cancelled, nothing done.
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks the collection to stop; it does so before the next file and between the blocks of
    /// a big one. Files already in place stay.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Whether [`Self::cancel`] was called.
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Files looked at so far, and the files to look at.
    pub fn files(&self) -> (u64, u64) {
        (
            self.done.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }
}

/// The block a copy moves between two cancel checks.
const COPY_BLOCK: usize = 1 << 20;

/// Copies `from` to `to` in blocks, stopping with [`AudioFileError::Cancelled`] when `progress`
/// says so.
fn copy_blocks(from: &Path, to: &Path, progress: &CollectProgress) -> Result<()> {
    let mut input = fs::File::open(from)?;
    let mut output = fs::File::create(to)?;
    let mut block = vec![0u8; COPY_BLOCK];
    loop {
        if progress.cancelled() {
            return Err(AudioFileError::Cancelled);
        }
        let n = input.read(&mut block)?;
        if n == 0 {
            break;
        }
        output.write_all(&block[..n])?;
    }
    output.flush()?;
    Ok(())
}

/// A project folder with its `Audio/` store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundle {
    root: PathBuf,
}

impl Bundle {
    /// Creates `root`, `root/Audio` and `root/Audio/.peaks` (all missing parents too). Harmless
    /// when they already exist.
    pub fn create(root: &Path) -> Result<Self> {
        let b = Self {
            root: root.to_path_buf(),
        };
        fs::create_dir_all(b.peaks_dir())?;
        Ok(b)
    }

    /// Opens an existing project folder. `Audio/` is created on first write, so a project
    /// without audio keeps working.
    pub fn open(root: &Path) -> Result<Self> {
        if !root.is_dir() {
            return Err(AudioFileError::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("project folder not found: {}", root.display()),
            )));
        }
        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    /// The project folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// `root/Audio`.
    pub fn audio_dir(&self) -> PathBuf {
        self.root.join(AUDIO_DIR)
    }

    /// `root/Audio/.peaks`.
    pub fn peaks_dir(&self) -> PathBuf {
        self.audio_dir().join(PEAKS_DIR)
    }

    /// `root/Audio/<hash>.wav`. A malformed hash maps to a fixed non-existent name inside
    /// `Audio/`, so a hostile project file cannot point outside the bundle.
    pub fn asset_path(&self, hash: &str) -> PathBuf {
        if is_valid_hash(hash) {
            self.audio_dir().join(format!("{hash}.wav"))
        } else {
            self.audio_dir().join(INVALID_NAME)
        }
    }

    /// `root/Audio/.peaks/<hash>.peaks` (same rule for malformed hashes).
    pub fn peaks_path(&self, hash: &str) -> PathBuf {
        if is_valid_hash(hash) {
            self.peaks_dir().join(format!("{hash}.peaks"))
        } else {
            self.peaks_dir().join("_invalid-hash.peaks")
        }
    }

    /// `root/Ara`: the plugin archives of ARA edits, one file per archive.
    pub fn ara_dir(&self) -> PathBuf {
        self.root.join(ARA_DIR)
    }

    /// `root/Ara/<hash>.ara`. A malformed hash maps to a fixed non-existent name inside `Ara/`,
    /// so a hostile project file cannot point outside the bundle.
    pub fn blob_path(&self, hash: &str) -> PathBuf {
        if is_valid_hash(hash) {
            self.ara_dir().join(format!("{hash}.ara"))
        } else {
            self.ara_dir().join("_invalid-hash.ara")
        }
    }

    /// Whether the blob file is present.
    pub fn blob_exists(&self, hash: &str) -> bool {
        is_valid_hash(hash) && self.blob_path(hash).is_file()
    }

    /// Stores `bytes` as `Ara/<sha256 of the bytes>.ara` (atomically, like an asset) unless a file
    /// of that name and size is there, and returns the hash. Empty bytes and more than
    /// [`MAX_BLOB_BYTES`] are refused.
    pub fn write_blob(&self, bytes: &[u8]) -> Result<String> {
        if bytes.is_empty() || bytes.len() as u64 > MAX_BLOB_BYTES {
            return Err(AudioFileError::InvalidData(format!(
                "a blob holds 1..={MAX_BLOB_BYTES} bytes, not {}",
                bytes.len()
            )));
        }
        let hash = bytes_hash(bytes);
        let path = self.blob_path(&hash);
        if fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
            return Ok(hash);
        }
        fs::create_dir_all(self.ara_dir())?;
        write_atomic(&path, |tmp| {
            fs::write(tmp, bytes)?;
            Ok(())
        })?;
        Ok(hash)
    }

    /// The bytes of blob `hash`. A file larger than [`MAX_BLOB_BYTES`] is refused before it is
    /// read, and one whose content does not hash to its name is refused after.
    pub fn read_blob(&self, hash: &str) -> Result<Vec<u8>> {
        check_hash(hash)?;
        let path = self.blob_path(hash);
        let size = fs::metadata(&path)?.len();
        if size > MAX_BLOB_BYTES {
            return Err(AudioFileError::InvalidData(format!(
                "blob {hash} is {size} bytes, above the {MAX_BLOB_BYTES} allowed"
            )));
        }
        let bytes = fs::read(&path)?;
        if bytes_hash(&bytes) != hash {
            return Err(AudioFileError::InvalidData(format!(
                "blob {hash} does not match its name"
            )));
        }
        Ok(bytes)
    }

    /// `root/PluginState`: the plugin states too large for the project text, one file per state.
    pub fn state_dir(&self) -> PathBuf {
        self.root.join(STATE_DIR)
    }

    /// `root/PluginState/<hash>.state`. A malformed hash maps to a fixed non-existent name inside
    /// `PluginState/`, so a hostile project file cannot point outside the bundle.
    pub fn state_path(&self, hash: &str) -> PathBuf {
        if is_valid_hash(hash) {
            self.state_dir().join(format!("{hash}.state"))
        } else {
            self.state_dir().join("_invalid-hash.state")
        }
    }

    /// Whether the state file is present.
    pub fn state_exists(&self, hash: &str) -> bool {
        is_valid_hash(hash) && self.state_path(hash).is_file()
    }

    /// Stores `bytes` as `PluginState/<hash>.state` (atomically) unless a file of that name and
    /// size is there. `hash` is the SHA-256 of `bytes` that the caller already has (a state is
    /// hashed once, see the model's `state_hash`); readers check it. Empty bytes and more than
    /// [`MAX_STATE_FILE_BYTES`] are refused.
    pub fn write_state_file(&self, hash: &str, bytes: &[u8]) -> Result<()> {
        check_hash(hash)?;
        if bytes.is_empty() || bytes.len() as u64 > MAX_STATE_FILE_BYTES {
            return Err(AudioFileError::InvalidData(format!(
                "a state file holds 1..={MAX_STATE_FILE_BYTES} bytes, not {}",
                bytes.len()
            )));
        }
        let path = self.state_path(hash);
        if fs::metadata(&path).is_ok_and(|m| m.len() == bytes.len() as u64) {
            return Ok(());
        }
        fs::create_dir_all(self.state_dir())?;
        write_atomic(&path, |tmp| {
            fs::write(tmp, bytes)?;
            Ok(())
        })
    }

    /// The bytes of state file `hash`, which the project says are `bytes` long. A file of another
    /// size is refused before it is read, and one whose content does not hash to its name is
    /// refused after. A file that is not there is an `Io` error of kind `NotFound`.
    pub fn read_state_file(&self, hash: &str, bytes: u64) -> Result<Vec<u8>> {
        check_hash(hash)?;
        if bytes == 0 || bytes > MAX_STATE_FILE_BYTES {
            return Err(AudioFileError::InvalidData(format!(
                "a state file holds 1..={MAX_STATE_FILE_BYTES} bytes, not {bytes}"
            )));
        }
        let path = self.state_path(hash);
        let mut file = File::open(&path)?;
        let size = file.metadata()?.len();
        if size != bytes {
            return Err(AudioFileError::InvalidData(format!(
                "state file {hash} is {size} bytes, the project says {bytes}"
            )));
        }
        let len = usize::try_from(bytes).map_err(|_| {
            AudioFileError::InvalidData(format!("state file {hash} is too large for this system"))
        })?;
        let mut data = Vec::new();
        data.try_reserve_exact(len).map_err(|_| {
            AudioFileError::InvalidData(format!(
                "no memory for the {bytes} bytes of state file {hash}"
            ))
        })?;
        data.resize(len, 0);
        io::Read::read_exact(&mut file, &mut data)?;
        if bytes_hash(&data) != hash {
            return Err(AudioFileError::InvalidData(format!(
                "state file {hash} does not match its name"
            )));
        }
        Ok(data)
    }

    /// State file hashes present in `PluginState/` that are not in `referenced`, sorted.
    pub fn state_orphans(&self, referenced: &BTreeSet<String>) -> Vec<String> {
        let mut found = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(self.state_dir()) {
            for path in entries.flatten().map(|e| e.path()) {
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "state")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && is_valid_hash(stem)
                    && !referenced.contains(stem)
                {
                    found.insert(stem.to_owned());
                }
            }
        }
        found.into_iter().collect()
    }

    /// Deletes the state files `PluginState/` holds that `referenced` does not list; returns their
    /// hashes, sorted. Other files in `PluginState/` are never touched.
    pub fn remove_state_orphans(&mut self, referenced: &BTreeSet<String>) -> Result<Vec<String>> {
        let orphans = self.state_orphans(referenced);
        for hash in &orphans {
            remove_if_present(&self.state_path(hash))?;
        }
        Ok(orphans)
    }

    /// Whether the asset file is present.
    pub fn exists(&self, hash: &str) -> bool {
        is_valid_hash(hash) && self.asset_path(hash).is_file()
    }

    /// Decodes `src`, converts it to `session_rate` if its rate differs, and stores it
    /// under its content hash unless that asset is already present. Importing the same audio
    /// again changes nothing on disk and returns an equal [`AssetInfo`].
    ///
    /// A file of more than [`crate::DEFAULT_MAX_SAMPLES`] samples is refused, and NaN or
    /// infinite samples are stored as silence (counted in [`AssetInfo::replaced_samples`]).
    pub fn import(&mut self, src: &Path, session_rate: u32) -> Result<AssetInfo> {
        self.import_counted(src, session_rate).map(|(info, _)| info)
    }

    /// [`Self::import`] that also returns the frames the file had before it was converted to
    /// `session_rate` (frame positions written against the file scale by the ratio of the two
    /// lengths).
    pub fn import_counted(&mut self, src: &Path, session_rate: u32) -> Result<(AssetInfo, u64)> {
        self.import_limited(src, session_rate, ImportLimits::default())
    }

    /// [`Self::import_counted`] within `limits`: a file that would decode to more is refused (see
    /// [`decode_file_for_import`]).
    pub fn import_limited(
        &mut self,
        src: &Path,
        session_rate: u32,
        limits: ImportLimits,
    ) -> Result<(AssetInfo, u64)> {
        let decoded = decode_file_for_import(src, session_rate, limits)?;
        let replaced = decoded.replaced;
        let original = decoded.audio.frames() as u64;
        let data = resample_owned(decoded.audio, session_rate)?;
        let name = src.file_name().map_or_else(
            || src.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let mut info = self.store(&data, &name)?;
        info.replaced_samples = replaced;
        Ok((info, original))
    }

    /// Stores audio that came from inside another file (a sample of a SoundFont) converted to
    /// `session_rate`, like [`Self::import_counted`]: the asset and the frames it had before.
    pub fn add_sample(
        &mut self,
        data: AudioData,
        session_rate: u32,
        name: &str,
    ) -> Result<(AssetInfo, u64)> {
        let original = data.frames() as u64;
        let data = resample_owned(data, session_rate)?;
        Ok((self.store(&data, name)?, original))
    }

    /// Stores already-decoded audio (a finished recording) the same way, without decoding.
    pub fn add_recording(&mut self, data: &AudioData, name: &str) -> Result<AssetInfo> {
        self.store(data, name)
    }

    /// [`Self::add_recording`] for audio that is not in memory and is too long to be: the same
    /// asset (hash, file bytes, peaks, [`AssetInfo`]) as `add_recording` gives for the same
    /// samples, made from blocks. `read(from, out)` fills `out` (one `Vec` per channel, all of
    /// one length) with the frames `from..` of the audio of `frames` frames; it is called for the
    /// whole range once per channel (the hash runs channel by channel), then once more for the
    /// file when the asset is new, and must give the same samples every time. Samples are stored
    /// as given, like `add_recording` stores them: a source that must not hand out NaN or
    /// infinity filters them itself.
    ///
    /// The memory held is one block of every channel besides the peaks, whatever `frames` is.
    /// An asset the bundle holds already is not written again, and no temporary file is left
    /// whether the store ends well, fails or finds the asset present.
    ///
    /// # Errors
    /// `Empty` for no frames, whatever `read` returns, or a failure writing the bundle: nothing
    /// is stored then.
    pub fn add_recording_from(
        &mut self,
        sample_rate: u32,
        channels: u16,
        frames: u64,
        name: &str,
        read: impl FnMut(u64, &mut [Vec<f32>]) -> Result<()>,
    ) -> Result<AssetInfo> {
        self.store_blocks(
            sample_rate,
            channels,
            frames,
            name,
            STORE_BLOCK_FRAMES,
            read,
        )
    }

    fn store_blocks(
        &mut self,
        sample_rate: u32,
        channels: u16,
        frames: u64,
        name: &str,
        block_frames: usize,
        mut read: impl FnMut(u64, &mut [Vec<f32>]) -> Result<()>,
    ) -> Result<AssetInfo> {
        if sample_rate == 0 {
            return Err(AudioFileError::InvalidData("sample rate is zero".into()));
        }
        if channels == 0 {
            return Err(AudioFileError::InvalidData("no channels".into()));
        }
        if frames == 0 {
            return Err(AudioFileError::Empty);
        }
        let nch = usize::from(channels);
        let block = block_frames.clamp(1, usize::try_from(frames).unwrap_or(usize::MAX));
        let mut planar = vec![vec![0.0f32; block]; nch];
        let mut hasher = ContentHasher::new(sample_rate, u32::from(channels), frames);
        let mut peaks = PeakBuilder::new(sample_rate, nch);
        for c in 0..nch {
            let mut at = 0u64;
            while at < frames {
                let take = (frames - at).min(block as u64) as usize;
                for ch in &mut planar {
                    ch.resize(take, 0.0);
                }
                read(at, &mut planar)?;
                hasher.update(&planar[c]);
                peaks.push(c, &planar[c]);
                at += take as u64;
            }
        }
        let hash = hasher.finish();
        let peaks = peaks.finish(frames)?;
        fs::create_dir_all(self.peaks_dir())?;
        let asset = self.asset_path(&hash);
        if !asset.is_file() {
            write_atomic(&asset, |tmp| {
                write_wav_f32_blocks(tmp, sample_rate, nch, frames, block, &mut read)
            })?;
        }
        if !self.peaks_path(&hash).is_file() {
            self.write_peaks(&hash, &peaks)?;
        }
        Ok(AssetInfo {
            hash,
            channels,
            sample_rate,
            frames,
            original_name: name.to_owned(),
            replaced_samples: 0,
        })
    }

    /// Resamples the stored asset `hash` to `rate` and stores the result as a new asset named
    /// `name` (the original stays). The copy has `round(frames * rate / old rate)` frames and
    /// is time-aligned with the original; a stored asset already at `rate` returns its own
    /// info.
    pub fn convert_rate(&mut self, hash: &str, rate: u32, name: &str) -> Result<AssetInfo> {
        let data = self.load(hash)?;
        let converted = resample_owned(data, rate)?;
        self.store(&converted, name)
    }

    /// [`Self::convert_rate`] for an asset this bundle may not hold: it is read from this bundle
    /// when it is here, else from the first of the bundle folders `sources` that has it, and only
    /// the converted copy is stored (here; the source bundles are never written). `AssetMissing`
    /// when no bundle has the asset.
    pub fn convert_rate_from(
        &mut self,
        sources: &[PathBuf],
        hash: &str,
        rate: u32,
        name: &str,
    ) -> Result<AssetInfo> {
        let data = if self.exists(hash) {
            self.load(hash)?
        } else {
            sources
                .iter()
                .filter_map(|root| Bundle::open(root).ok())
                .find(|b| b.exists(hash))
                .ok_or_else(|| AudioFileError::AssetMissing {
                    hash: hash.to_owned(),
                })?
                .load(hash)?
        };
        let converted = resample_owned(data, rate)?;
        self.store(&converted, name)
    }

    fn store(&mut self, data: &AudioData, name: &str) -> Result<AssetInfo> {
        data.validate()?;
        if data.frames() == 0 {
            return Err(AudioFileError::Empty);
        }
        let hash = content_hash(data);
        fs::create_dir_all(self.peaks_dir())?;
        let asset = self.asset_path(&hash);
        if !asset.is_file() {
            write_atomic(&asset, |tmp| write_wav_f32(tmp, data))?;
        }
        let peaks = self.peaks_path(&hash);
        if !peaks.is_file() {
            self.write_peaks(&hash, &PeakPyramid::build(data)?)?;
        }
        Ok(AssetInfo {
            hash,
            channels: data.channels.len() as u16,
            sample_rate: data.sample_rate,
            frames: data.frames() as u64,
            original_name: name.to_owned(),
            replaced_samples: 0,
        })
    }

    fn write_peaks(&self, hash: &str, pyramid: &PeakPyramid) -> Result<()> {
        let bytes = pyramid.to_bytes();
        write_atomic(&self.peaks_path(hash), |tmp| {
            fs::write(tmp, &bytes)?;
            Ok(())
        })
    }

    fn require(&self, hash: &str) -> Result<PathBuf> {
        check_hash(hash)?;
        let path = self.asset_path(hash);
        if path.is_file() {
            Ok(path)
        } else {
            Err(AudioFileError::AssetMissing {
                hash: hash.to_owned(),
            })
        }
    }

    /// Loads a whole asset into memory. A NaN or infinite sample reads as silence.
    pub fn load(&self, hash: &str) -> Result<AudioData> {
        read_wav_f32(&self.require(hash)?)
    }

    /// [`Self::load`] that also counts the non-finite samples it replaced (an asset this crate
    /// stored has none; a file placed in the bundle by hand can).
    pub fn load_counted(&self, hash: &str) -> Result<crate::Decoded> {
        crate::read_wav_f32_limited(&self.require(hash)?, u64::MAX)
    }

    /// Opens a seekable streaming reader over an asset (for assets too large for RAM).
    pub fn stream_reader(&self, hash: &str) -> Result<WavStreamReader> {
        WavStreamReader::open(&self.require(hash)?)
    }

    /// Loads the cached peak pyramid. A missing or unreadable cache is regenerated from the
    /// asset (and written back, best effort); a missing asset is `AssetMissing`.
    pub fn load_peaks(&self, hash: &str) -> Result<PeakPyramid> {
        let asset = self.require(hash)?;
        if let Ok(bytes) = fs::read(self.peaks_path(hash))
            && let Ok(pyramid) = PeakPyramid::from_bytes(&bytes)
        {
            return Ok(pyramid);
        }
        let pyramid = PeakPyramid::build(&read_wav_f32(&asset)?)?;
        let _ = fs::create_dir_all(self.peaks_dir());
        let _ = self.write_peaks(hash, &pyramid);
        Ok(pyramid)
    }

    /// Copies the `Audio/` tree (assets and peak caches) and the `Ara/` folder (plugin
    /// archives) of `from_root` into `to_root`, for Save As. Files already present with the same size are kept (assets are immutable). The
    /// project file itself is the caller's to write with [`save_text_atomic`].
    pub fn copy_bundle(from_root: &Path, to_root: &Path) -> Result<Bundle> {
        let from = Bundle::open(from_root)?;
        let to = Bundle::create(to_root)?;
        copy_dir(&from.audio_dir(), &to.audio_dir())?;
        if from.state_dir().is_dir() {
            copy_dir(&from.state_dir(), &to.state_dir())?;
        }
        if from.ara_dir().is_dir() {
            copy_dir(&from.ara_dir(), &to.ara_dir())?;
        }
        Ok(to)
    }

    /// Brings the assets `wanted` into this bundle: the ones it lacks are copied (with their
    /// peak caches) from the first of the bundle folders `sources` that holds them. Nothing in a
    /// source is changed or deleted, and nothing outside this bundle is written; a source that is
    /// this bundle, or is not a folder, is skipped. Assets are named by content, so a file found
    /// in any source is the one wanted. The report says what was copied, what was already here
    /// and what no source had.
    ///
    /// # Errors
    /// Reading a source file or writing into this bundle failed; the files copied so far stay.
    pub fn collect_from(
        &self,
        sources: &[PathBuf],
        wanted: &BTreeSet<String>,
    ) -> Result<CollectReport> {
        self.collect_from_with(sources, wanted, &CollectProgress::new())
    }

    /// The bundle folders of `sources` that can be read, without this bundle itself.
    fn readable_sources(&self, sources: &[PathBuf]) -> Vec<Bundle> {
        sources
            .iter()
            .filter(|root| root.as_path() != self.root.as_path())
            .filter_map(|root| Bundle::open(root).ok())
            .collect()
    }

    /// What [`Self::collect_from`] would do, with nothing written: which of the assets `wanted`
    /// it would copy (and how big each file is), which the bundle holds already and which no
    /// source has.
    pub fn plan_collect(&self, sources: &[PathBuf], wanted: &BTreeSet<String>) -> CollectPlan {
        plan_collect_into(&self.root, sources, wanted)
    }

    /// [`Self::collect_from`] that `progress` can cancel from another thread and that counts the
    /// assets it has looked at. A cancelled collection returns what it did with
    /// [`CollectReport::cancelled`] set; the files it copied stay and none is half written.
    ///
    /// # Errors
    /// Reading a source file or writing into this bundle failed; the files copied so far stay.
    pub fn collect_from_with(
        &self,
        sources: &[PathBuf],
        wanted: &BTreeSet<String>,
        progress: &CollectProgress,
    ) -> Result<CollectReport> {
        let mut report = CollectReport::default();
        let sources = self.readable_sources(sources);
        progress.total.store(wanted.len() as u64, Ordering::Relaxed);
        progress.done.store(0, Ordering::Relaxed);
        for hash in wanted {
            if progress.cancelled() {
                report.cancelled = true;
                return Ok(report);
            }
            if self.exists(hash) {
                report.present.push(hash.clone());
            } else if let Some(source) = sources.iter().find(|s| s.exists(hash)) {
                fs::create_dir_all(self.peaks_dir())?;
                let from = source.asset_path(hash);
                let copied = write_atomic(&self.asset_path(hash), |tmp| {
                    copy_blocks(&from, tmp, progress)
                });
                match copied {
                    Ok(()) => {}
                    Err(AudioFileError::Cancelled) => {
                        report.cancelled = true;
                        return Ok(report);
                    }
                    Err(e) => return Err(e),
                }
                report.bytes += fs::metadata(self.asset_path(hash)).map_or(0, |m| m.len());
                let peaks = source.peaks_path(hash);
                if peaks.is_file() {
                    // A cache: a copy that fails is rebuilt on demand.
                    let _ = write_atomic(&self.peaks_path(hash), |tmp| {
                        fs::copy(&peaks, tmp)?;
                        Ok(())
                    });
                }
                report.copied.push(hash.clone());
            } else {
                report.missing.push(hash.clone());
            }
            progress.done.fetch_add(1, Ordering::Relaxed);
        }
        Ok(report)
    }

    /// Another project file lives in this folder (or directly in one of its subfolders): the
    /// `Audio/` store may hold audio that project uses, so nothing in it may be treated as an
    /// orphan. `file` is the project being saved; it never counts as another project.
    pub fn shared_with_other_projects(&self, file: &Path) -> bool {
        let own = fs::canonicalize(file).ok();
        let is_other = |path: &Path| {
            path.extension().is_some_and(|e| e == "atomik")
                && path != file
                && match (&own, fs::canonicalize(path).ok()) {
                    (Some(a), Some(b)) => *a != b,
                    _ => true,
                }
        };
        let Ok(entries) = fs::read_dir(&self.root) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if is_other(&path) {
                    return true;
                }
            } else if path.is_dir()
                && let Ok(inner) = fs::read_dir(&path)
                && inner
                    .flatten()
                    .any(|e| e.path().is_file() && is_other(&e.path()))
            {
                return true;
            }
        }
        false
    }

    /// Asset hashes present in `Audio/` that are not in `referenced`, sorted. An unreadable
    /// `Audio/` directory reports no orphans.
    pub fn orphans(&self, referenced: &BTreeSet<String>) -> Vec<String> {
        let mut found = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(self.audio_dir()) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || path.extension().is_none_or(|e| e != "wav") {
                    continue;
                }
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && is_valid_hash(stem)
                    && !referenced.contains(stem)
                {
                    found.insert(stem.to_owned());
                }
            }
        }
        found.into_iter().collect()
    }

    /// Blob hashes present in `Ara/` that are not in `referenced`, sorted.
    pub fn blob_orphans(&self, referenced: &BTreeSet<String>) -> Vec<String> {
        let mut found = BTreeSet::new();
        if let Ok(entries) = fs::read_dir(self.ara_dir()) {
            for path in entries.flatten().map(|e| e.path()) {
                if path.is_file()
                    && path.extension().is_some_and(|e| e == "ara")
                    && let Some(stem) = path.file_stem().and_then(|s| s.to_str())
                    && is_valid_hash(stem)
                    && !referenced.contains(stem)
                {
                    found.insert(stem.to_owned());
                }
            }
        }
        found.into_iter().collect()
    }

    /// Deletes the blobs `Ara/` holds that `referenced` does not list; returns their hashes,
    /// sorted. Other files in `Ara/` are never touched.
    pub fn remove_blob_orphans(&mut self, referenced: &BTreeSet<String>) -> Result<Vec<String>> {
        let orphans = self.blob_orphans(referenced);
        for hash in &orphans {
            remove_if_present(&self.blob_path(hash))?;
        }
        Ok(orphans)
    }

    /// Brings the blobs `wanted` into this bundle from the first of `sources` that holds each
    /// (see [`Self::collect_from`]); nothing in a source changes.
    pub fn collect_blobs_from(
        &self,
        sources: &[PathBuf],
        wanted: &BTreeSet<String>,
    ) -> Result<CollectReport> {
        let mut report = CollectReport::default();
        let sources = self.readable_sources(sources);
        for hash in wanted {
            if self.blob_exists(hash) {
                report.present.push(hash.clone());
            } else if let Some(source) = sources.iter().find(|s| s.blob_exists(hash)) {
                fs::create_dir_all(self.ara_dir())?;
                let from = source.blob_path(hash);
                write_atomic(&self.blob_path(hash), |tmp| {
                    fs::copy(&from, tmp)?;
                    Ok(())
                })?;
                report.bytes += fs::metadata(self.blob_path(hash)).map_or(0, |m| m.len());
                report.copied.push(hash.clone());
            } else {
                report.missing.push(hash.clone());
            }
        }
        Ok(report)
    }

    /// Deletes the orphans (and their peak caches) plus stale `*.tmp~` leftovers from crashed
    /// writes. Returns the removed hashes, sorted. Other files in `Audio/` are never touched.
    pub fn remove_orphans(&mut self, referenced: &BTreeSet<String>) -> Result<Vec<String>> {
        let orphans = self.orphans(referenced);
        for hash in &orphans {
            remove_if_present(&self.asset_path(hash))?;
            remove_if_present(&self.peaks_path(hash))?;
        }
        for dir in [
            self.audio_dir(),
            self.peaks_dir(),
            self.ara_dir(),
            self.state_dir(),
        ] {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() && path.to_string_lossy().ends_with(TEMP_SUFFIX) {
                        remove_if_present(&path)?;
                    }
                }
            }
        }
        Ok(orphans)
    }
}

/// [`Bundle::plan_collect`] for the bundle folder `root`, which need not exist yet (nothing is
/// created: a folder that is not there holds none of the assets).
pub fn plan_collect_into(
    root: &Path,
    sources: &[PathBuf],
    wanted: &BTreeSet<String>,
) -> CollectPlan {
    let target = Bundle {
        root: root.to_path_buf(),
    };
    let mut plan = CollectPlan::default();
    let sources = target.readable_sources(sources);
    for hash in wanted {
        if target.exists(hash) {
            plan.present.push(hash.clone());
        } else if let Some(source) = sources.iter().find(|s| s.exists(hash)) {
            let size = fs::metadata(source.asset_path(hash)).map_or(0, |m| m.len());
            plan.to_copy.push((hash.clone(), size));
        } else {
            plan.missing.push(hash.clone());
        }
    }
    plan
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let entries = match fs::read_dir(from) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let mut paths: Vec<PathBuf> = entries
        .collect::<io::Result<Vec<_>>>()?
        .iter()
        .map(|e| e.path())
        .collect();
    paths.sort();
    for src in paths {
        let Some(name) = src.file_name() else {
            continue;
        };
        let dst = to.join(name);
        if src.is_dir() {
            copy_dir(&src, &dst)?;
        } else if !src.to_string_lossy().ends_with(TEMP_SUFFIX) {
            let same = fs::metadata(&dst)
                .is_ok_and(|d| d.len() == fs::metadata(&src).map_or(u64::MAX, |s| s.len()));
            if !same {
                write_atomic(&dst, |tmp| {
                    fs::copy(&src, tmp)?;
                    Ok(())
                })?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir()
            .join("atomik-audio-file-bundle-unit")
            .join(format!("{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn failure_midway_through_the_write_leaves_the_target_untouched_and_no_temp() {
        let d = dir("midway");
        let target = d.join("project.atomik");
        save_text_atomic(&target, "old contents").unwrap();
        let err = write_atomic(&target, |tmp| {
            fs::write(tmp, b"new conte")?; // partial write, then the "disk" fails
            Err(AudioFileError::Io(io::Error::other("simulated disk full")))
        });
        assert!(err.is_err());
        assert_eq!(fs::read_to_string(&target).unwrap(), "old contents");
        assert!(!temp_path(&target).exists());
        let names: Vec<_> = fs::read_dir(&d)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["project.atomik"]);
    }

    #[test]
    fn failure_before_the_first_save_creates_no_target() {
        let d = dir("first");
        let target = d.join("new.atomik");
        let err = write_atomic(&target, |tmp| {
            fs::write(tmp, b"partial")?;
            Err(AudioFileError::Io(io::Error::other("simulated crash")))
        });
        assert!(err.is_err());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 0);
    }

    #[test]
    fn hash_validation() {
        assert!(is_valid_hash(&"ab".repeat(32)));
        assert!(!is_valid_hash(&"AB".repeat(32)));
        assert!(!is_valid_hash(&"ab".repeat(31)));
    }
}

#[cfg(test)]
#[path = "bundle_blocks_tests.rs"]
mod blocks_tests;
