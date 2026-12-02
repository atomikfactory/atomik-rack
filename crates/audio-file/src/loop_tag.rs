//! Writing the tempo of a song into an exported file: the loop-metadata chunk of a WAV file
//! (`acid`) and of an AIFF or AIFF-C file (`basc` and a text note), so a sampler or a DAW that
//! reads those chunks offers the file at the tempo it was made at. [`crate::read_file_meta`]
//! reads the same chunks back, which is how the program's own import finds the tempo again.
//!
//! The chunks are appended to a finished file: the audio and every header the writer made
//! stay byte for byte as they were, only the size of the container grows. Nothing here
//! allocates from a size a file states, and a file that is not the container it says is
//! refused instead of changed.

use crate::error::{AudioFileError, Result};
use crate::meta::{META_BPM_MAX, META_BPM_MIN};
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// The mode of the key a file is tagged with, as far as the chunks can say it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagMode {
    /// A major scale.
    Major,
    /// A natural minor scale.
    Minor,
    /// Any other scale: the root is known, the mode is not one of the two.
    Other,
}

/// What an exported file says about the music it holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopTag {
    /// The tempo in BPM, within [`META_BPM_MIN`]..=[`META_BPM_MAX`].
    pub tempo_bpm: f64,
    /// The number of beats the audio holds, when it is a whole number of them (at least 1).
    pub beats: Option<u32>,
    /// The meter of the music as numerator and denominator (4/4 when the song says nothing).
    pub meter: (u16, u16),
    /// The key: the root pitch class (`0..12`, C = 0) and the mode.
    pub key: Option<(u8, TagMode)>,
}

impl LoopTag {
    /// A tag for `tempo_bpm` alone, in 4/4.
    pub fn new(tempo_bpm: f64) -> Self {
        Self {
            tempo_bpm,
            beats: None,
            meter: (4, 4),
            key: None,
        }
    }

    fn checked(&self) -> Result<()> {
        if self.tempo_bpm.is_finite() && (META_BPM_MIN..=META_BPM_MAX).contains(&self.tempo_bpm) {
            Ok(())
        } else {
            Err(AudioFileError::InvalidData(format!(
                "a tempo of {} BPM cannot be written to a file",
                self.tempo_bpm
            )))
        }
    }
}

/// The MIDI note the root pitch class is written as in a WAV file (the octave is not part of a
/// key, the reader keeps the pitch class).
const WAV_ROOT_BASE: u16 = 60;
/// The `acid` flag that says the root note field is set.
pub(crate) const ACID_ROOT_SET: u32 = 0x02;

/// The bytes of the `acid` chunk of `tag`, header included.
pub fn acid_chunk(tag: &LoopTag) -> Vec<u8> {
    let mut b = Vec::with_capacity(24);
    let (flags, root) = match tag.key {
        Some((root, _)) => (ACID_ROOT_SET, WAV_ROOT_BASE + u16::from(root % 12)),
        None => (0, WAV_ROOT_BASE),
    };
    b.extend(flags.to_le_bytes());
    b.extend(root.to_le_bytes());
    b.extend(0x8000u16.to_le_bytes());
    b.extend(0f32.to_le_bytes());
    b.extend(tag.beats.unwrap_or(0).to_le_bytes());
    b.extend(tag.meter.1.to_le_bytes());
    b.extend(tag.meter.0.to_le_bytes());
    b.extend((tag.tempo_bpm as f32).to_le_bytes());
    let mut out = b"acid".to_vec();
    out.extend((b.len() as u32).to_le_bytes());
    out.extend(b);
    out
}

/// The scale type of the AIFF `basc` chunk: 0 none, 1 minor, 2 major, 4 any other.
pub(crate) fn basc_scale(mode: TagMode) -> u16 {
    match mode {
        TagMode::Minor => 1,
        TagMode::Major => 2,
        TagMode::Other => 4,
    }
}

/// The text of the note that carries the tempo in an AIFF file, such as `120 BPM`.
fn tempo_text(bpm: f64) -> String {
    let text = format!("{bpm:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} BPM")
}

/// The bytes of the chunks an AIFF or AIFF-C file gets for `tag`: `basc` (the beats, the key
/// and the meter) when there is anything to say in it, then an `ANNO` note with the tempo.
pub fn aiff_chunks(tag: &LoopTag) -> Vec<u8> {
    let mut out = Vec::new();
    let chunk = |out: &mut Vec<u8>, id: &[u8; 4], body: &[u8]| {
        out.extend_from_slice(id);
        out.extend((body.len() as u32).to_be_bytes());
        out.extend_from_slice(body);
        if body.len() % 2 == 1 {
            out.push(0);
        }
    };
    if tag.beats.is_some() || tag.key.is_some() {
        let mut b = Vec::with_capacity(18);
        let (root, scale) = tag.key.map_or((0, 0), |(root, mode)| {
            (u16::from(root % 12), basc_scale(mode))
        });
        b.extend(1u32.to_be_bytes());
        b.extend(tag.beats.unwrap_or(0).to_be_bytes());
        b.extend(root.to_be_bytes());
        b.extend(scale.to_be_bytes());
        b.extend(tag.meter.0.to_be_bytes());
        b.extend(tag.meter.1.to_be_bytes());
        b.extend(u16::from(tag.beats.is_some()).to_be_bytes());
        chunk(&mut out, b"basc", &b);
    }
    chunk(&mut out, b"ANNO", tempo_text(tag.tempo_bpm).as_bytes());
    out
}

/// Appends `tag` to the finished WAV file at `path` (an `acid` chunk) and grows the RIFF size.
///
/// # Errors
/// The tempo is out of range, the file is not a RIFF/WAVE file, or an I/O error.
pub fn tag_wav_file(path: &Path, tag: &LoopTag) -> Result<()> {
    append(path, tag, Container::Wave)
}

/// Appends `tag` to the finished AIFF or AIFF-C file at `path` (a `basc` chunk and a tempo
/// note) and grows the FORM size.
///
/// # Errors
/// The tempo is out of range, the file is not an AIFF file, or an I/O error.
pub fn tag_aiff_file(path: &Path, tag: &LoopTag) -> Result<()> {
    append(path, tag, Container::Aiff)
}

#[derive(Clone, Copy)]
enum Container {
    Wave,
    Aiff,
}

fn append(path: &Path, tag: &LoopTag, container: Container) -> Result<()> {
    tag.checked()?;
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let len = file.seek(SeekFrom::End(0))?;
    let mut head = [0u8; 12];
    file.seek(SeekFrom::Start(0))?;
    let known = len >= 12 && file.read_exact(&mut head).is_ok();
    let ok = known
        && match container {
            Container::Wave => &head[..4] == b"RIFF" && &head[8..12] == b"WAVE",
            Container::Aiff => {
                &head[..4] == b"FORM" && (&head[8..12] == b"AIFF" || &head[8..12] == b"AIFC")
            }
        };
    if !ok {
        return Err(AudioFileError::InvalidData(
            "the file is not the container its tempo is written to".into(),
        ));
    }
    let mut add = match container {
        Container::Wave => acid_chunk(tag),
        Container::Aiff => aiff_chunks(tag),
    };
    // Chunks start on an even offset.
    if len % 2 == 1 {
        add.insert(0, 0);
    }
    let total = len + add.len() as u64;
    let size = u32::try_from(total - 8)
        .map_err(|_| AudioFileError::InvalidData("the file is too large to tag".into()))?;
    file.seek(SeekFrom::End(0))?;
    file.write_all(&add)?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&match container {
        Container::Wave => size.to_le_bytes(),
        Container::Aiff => size.to_be_bytes(),
    })?;
    file.flush()?;
    Ok(())
}
