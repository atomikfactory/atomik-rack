//! DAWproject songs (`.dawproject`): the open exchange format of Bitwig Studio, Studio One and
//! Cubase (14 and later).
//!
//! The file is a zip of `project.xml` (plus `metadata.xml`, the audio files and the plugin
//! states). The reader returns the same [`Song`] the Reason reader does, so the app's import
//! dialog and the model command need nothing new:
//!
//! - the transport's tempo and time signature, and the arrangement's tempo and time signature
//!   automation (a point whose `interpolation` is `linear` ramps to the next, `hold` steps);
//! - each track that holds clips, with the track's name, the first instrument device on its
//!   channel (a VST3 by class id with its `.vstpreset` state, other plugins by name, a built-in
//!   device by its name) and its note and audio clips;
//! - **time units**: every timeline is in beats or in seconds (`timeUnit`, and the clip's
//!   `contentTimeUnit` for its content). Seconds are placed through the song's tempo map, so a
//!   seconds timeline over automated tempo lands where it sounds;
//! - clips are flattened: nested clip timelines, `playStart`, `playStop` and loops
//!   (`loopStart`, `loopEnd`) become plain note clips (a looped clip's notes are repeated to fill
//!   it) and plain audio clips (one per pass); disabled clips are left out;
//! - audio plays from the file the clip names: embedded in the zip (`audio/...`) or external,
//!   relative to the folder of the project file. Warped audio plays at its original speed (the
//!   import says so), starting at the right place in the file.
//!
//! Everything the song holds that cannot come over (mixer settings, effects, automation, markers,
//! scenes, fades, stretching) is counted in [`Song::warnings`] for the import report.
//!
//! The file is hostile input: entry sizes, element counts, nesting, note counts and loop repeats
//! are all capped by [`Limits`], names of zip entries are checked before use and nothing is
//! written to disk. Spec: <https://github.com/bitwig/dawproject> (MIT).

mod walk;
mod xml;
mod zip;

use crate::reason::{Blob, Song};
use crate::{Error, Result};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use zip::{Archive, safe_name};

/// Limits on what a project may make the reader allocate or do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most files in the archive.
    pub entries: usize,
    /// Largest `project.xml`, in bytes.
    pub xml_bytes: u64,
    /// Most XML elements.
    pub elements: usize,
    /// Deepest XML nesting.
    pub depth: usize,
    /// Largest plugin state file, in bytes.
    pub state_bytes: u64,
    /// Most bytes of plugin state files read in all.
    pub total_state_bytes: u64,
    /// Largest embedded audio file, in bytes.
    pub audio_bytes: u64,
    /// Most tracks that hold clips.
    pub tracks: usize,
    /// Most clips visited (at any nesting).
    pub clips: usize,
    /// Most notes in one clip.
    pub clip_notes: usize,
    /// Most notes in the whole project.
    pub notes: usize,
    /// Most passes of one looped clip.
    pub loop_repeats: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            entries: 100_000,
            xml_bytes: 256 << 20,
            elements: 3_000_000,
            depth: 64,
            state_bytes: 64 << 20,
            total_state_bytes: 512 << 20,
            audio_bytes: 2 << 30,
            tracks: 4096,
            clips: 500_000,
            clip_notes: 1 << 20,
            notes: 4 << 20,
            loop_repeats: 10_000,
        }
    }
}

/// Where a recording's audio file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioRef {
    /// An entry of the archive (its safe name).
    Embedded(String),
    /// A file next to the project (or at an absolute path the project names).
    External(PathBuf),
}

/// The audio of one recording, ready to decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioSource {
    /// An embedded file, read from the archive.
    Bytes {
        /// The file's bytes.
        bytes: Vec<u8>,
        /// Its extension (`wav`, `flac`, ...), a probe hint.
        ext: String,
    },
    /// An external file the caller opens.
    File(PathBuf),
}

/// What the reader asks of the files around `project.xml`.
pub(crate) trait Files {
    /// A plugin state file, or `None` when it is missing, unsafe or over the limits.
    fn state(&mut self, path: &str, external: bool) -> Option<Vec<u8>>;
    /// Where the audio file `path` is, or `None` when it is missing or unsafe.
    fn audio(&mut self, path: &str, external: bool) -> Option<AudioRef>;
}

/// What the XML holds, before the files around it are used.
pub(crate) struct Parsed {
    pub(crate) song: Song,
    pub(crate) audio: Vec<AudioRef>,
    pub(crate) application: String,
}

/// An open DAWproject file: the parsed song and the archive its audio is read from.
#[derive(Debug)]
pub struct DawProjectFile<R = File> {
    archive: Archive<R>,
    limits: Limits,
    audio: Vec<AudioRef>,
    /// The song.
    pub song: Song,
    /// The program that saved it (`Bitwig Studio 5.0`), empty when the file does not say.
    pub application: String,
}

impl DawProjectFile<File> {
    /// Opens and parses the project at `path`. External audio is looked up next to it.
    ///
    /// # Errors
    /// [`Error::Unsupported`] for a file that is not a DAWproject, [`Error::Format`] for a
    /// damaged one, [`Error::TooLarge`] past `limits`.
    pub fn open(path: &Path, limits: Limits) -> Result<Self> {
        let file = File::open(path)?;
        Self::from_reader(file, path.parent(), limits)
    }
}

impl<R: Read + Seek> DawProjectFile<R> {
    /// Parses the project in `reader`. `base` is the folder external files are found relative
    /// to (`None`: there are none).
    ///
    /// # Errors
    /// As [`DawProjectFile::open`].
    pub fn from_reader(reader: R, base: Option<&Path>, limits: Limits) -> Result<Self> {
        let mut archive = Archive::new(reader, limits.entries)?;
        let at = archive.find("project.xml").ok_or_else(|| {
            Error::Unsupported("no project.xml: this is not a DAWproject file".into())
        })?;
        let xml = archive.read(at, limits.xml_bytes)?;
        let parsed = {
            let mut files = ArchiveFiles {
                archive: &mut archive,
                base,
                limits,
                state_used: 0,
            };
            walk::parse(&xml, &mut files, &limits)?
        };
        Ok(Self {
            archive,
            limits,
            audio: parsed.audio,
            song: parsed.song,
            application: parsed.application,
        })
    }

    /// The audio of recording `blob` (an index into [`Song::blobs`]).
    ///
    /// # Errors
    /// [`Error::Format`] for a missing or damaged entry, [`Error::TooLarge`] past the limit.
    pub fn audio(&mut self, blob: usize) -> Result<AudioSource> {
        let aref = self
            .audio
            .get(blob)
            .cloned()
            .ok_or_else(|| Error::Format(format!("no audio {blob}")))?;
        match aref {
            AudioRef::External(path) => Ok(AudioSource::File(path)),
            AudioRef::Embedded(name) => {
                let at = self
                    .archive
                    .find(&name)
                    .ok_or_else(|| Error::Format(format!("{name} is not in the archive")))?;
                let bytes = self.archive.read(at, self.limits.audio_bytes)?;
                let ext = name
                    .rsplit_once('.')
                    .map_or(String::new(), |(_, e)| e.to_owned());
                Ok(AudioSource::Bytes { bytes, ext })
            }
        }
    }
}

/// Reads the XML of a project alone, with no files around it (every audio file counts as
/// present, no state file exists): what the fuzz target feeds.
///
/// # Errors
/// As [`DawProjectFile::open`].
pub fn parse_xml(xml: &[u8], limits: Limits) -> Result<Song> {
    struct NoFiles;
    impl Files for NoFiles {
        fn state(&mut self, _: &str, _: bool) -> Option<Vec<u8>> {
            None
        }
        fn audio(&mut self, path: &str, _: bool) -> Option<AudioRef> {
            Some(AudioRef::Embedded(path.to_owned()))
        }
    }
    walk::parse(xml, &mut NoFiles, &limits).map(|p| p.song)
}

/// The files of an open archive and of the folder next to it.
struct ArchiveFiles<'a, R> {
    archive: &'a mut Archive<R>,
    base: Option<&'a Path>,
    limits: Limits,
    state_used: u64,
}

impl<R> ArchiveFiles<'_, R> {
    /// An external path: relative to the project's folder, or absolute.
    fn external(&self, path: &str) -> Option<PathBuf> {
        if path.is_empty() || path.contains('\0') {
            return None;
        }
        let p = Path::new(path);
        if p.is_absolute() {
            Some(p.to_path_buf())
        } else {
            let rel = path.replace('\\', "/");
            self.base.map(|b| b.join(rel))
        }
    }
}

impl<R: Read + Seek> Files for ArchiveFiles<'_, R> {
    fn state(&mut self, path: &str, external: bool) -> Option<Vec<u8>> {
        let cap = self.limits.state_bytes.min(
            self.limits
                .total_state_bytes
                .saturating_sub(self.state_used),
        );
        let bytes = if external {
            let p = self.external(path)?;
            let len = std::fs::metadata(&p).ok()?.len();
            if len > cap {
                return None;
            }
            std::fs::read(p).ok()?
        } else {
            let at = self.archive.find(&safe_name(path)?)?;
            self.archive.read(at, cap).ok()?
        };
        self.state_used += bytes.len() as u64;
        Some(bytes)
    }

    fn audio(&mut self, path: &str, external: bool) -> Option<AudioRef> {
        if external {
            let p = self.external(path)?;
            p.is_file().then_some(AudioRef::External(p))
        } else {
            let name = safe_name(path)?;
            self.archive.find(&name)?;
            Some(AudioRef::Embedded(name))
        }
    }
}

/// The name a track gets when the file names none.
fn unnamed(index: usize) -> String {
    format!("Track {}", index + 1)
}

/// What the report lists, with the quantities counted while reading.
#[derive(Debug, Default)]
pub(crate) struct Report {
    pub(crate) disabled_clips: usize,
    pub(crate) clips_without_length: usize,
    pub(crate) stretched_audio: usize,
    pub(crate) missing_audio: BTreeSet<String>,
    pub(crate) automation_lanes: usize,
    pub(crate) markers: usize,
    pub(crate) scenes: usize,
    pub(crate) launcher_slots: usize,
    pub(crate) fades: usize,
    pub(crate) over_limit: BTreeSet<&'static str>,
    pub(crate) builtin: BTreeSet<String>,
    pub(crate) effects: BTreeSet<String>,
    pub(crate) state_lost: BTreeSet<String>,
    pub(crate) odd: BTreeSet<String>,
}

impl Report {
    /// The report lines, each a short phrase (the app puts "not imported:" before them).
    pub(crate) fn lines(&self, application: &str) -> Vec<String> {
        let mut out = Vec::new();
        let list = |s: &BTreeSet<String>| s.iter().take(8).cloned().collect::<Vec<_>>().join(", ");
        if !self.builtin.is_empty() {
            out.push(format!(
                "built-in instrument(s) of {}, played by a built-in instrument: {}",
                if application.is_empty() {
                    "the other program"
                } else {
                    application
                },
                list(&self.builtin)
            ));
        }
        if !self.state_lost.is_empty() {
            out.push(format!(
                "the saved sound of plugin(s) other than VST3 (or a state that could not be read): {}",
                list(&self.state_lost)
            ));
        }
        if !self.effects.is_empty() {
            out.push(format!("effect devices: {}", list(&self.effects)));
        }
        out.push("mixer settings (volume, pan, mute, solo, sends) and track colours".into());
        let n = |count: usize, what: &str| (count > 0).then(|| format!("{count} {what}"));
        out.extend(
            [
                n(
                    self.automation_lanes,
                    "automation lane(s) other than tempo and time signature",
                ),
                n(self.markers, "marker(s)"),
                n(
                    self.scenes + self.launcher_slots,
                    "clip launcher scene(s) and slot(s)",
                ),
                n(self.fades, "audio clip fade(s)"),
                n(self.disabled_clips, "disabled clip(s)"),
                n(self.clips_without_length, "clip(s) without a length"),
                n(
                    self.stretched_audio,
                    "time-stretched (warped) audio clip(s), played at their original speed",
                ),
            ]
            .into_iter()
            .flatten(),
        );
        if !self.missing_audio.is_empty() {
            out.push(format!(
                "audio file(s) that are not in the project or next to it: {}",
                list(&self.missing_audio)
            ));
        }
        for what in &self.over_limit {
            out.push(format!(
                "part of the project, past the reader's limit on {what}"
            ));
        }
        out.extend(self.odd.iter().cloned());
        out
    }
}

/// The blob of an audio file the song names.
pub(crate) fn blob(index: usize, channels: u16, sample_rate: u32, frames: u64) -> Blob {
    Blob {
        stream: u32::try_from(index).unwrap_or(u32::MAX),
        channels,
        sample_rate,
        frames,
        id: [0; 16],
    }
}

#[cfg(test)]
mod tests;
