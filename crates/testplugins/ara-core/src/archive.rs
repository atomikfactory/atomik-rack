//! The archive of the test plug-in: a versioned binary of every source and modification by
//! persistent id. Restore maps by persistent id and fails cleanly on a corrupt archive.
//!
//! ```text
//! "ATRA" | version u32 | sources u32 | { id } | modifications u32 | { id, source id, edits u32,
//!   { start u64, end u64, gain u32, flip u8 (version 2 only) } } | checksum u64 (FNV-1a)
//! ```
//!
//! Strings are a `u16` length and bytes. Everything is little endian. Version 1 is the older
//! format (no inversion flag): a plug-in of the second flavor writes it, so a host that moves an
//! archive between the two sees the archive ids and compatible ids do their work.

use crate::model::Edit;

/// The archive id the current format is stored under.
pub const ARCHIVE_ID_V2: &str = "atomik.test.ara.archive.2";
/// The archive id of the older format.
pub const ARCHIVE_ID_V1: &str = "atomik.test.ara.archive.1";

/// Most sources, modifications or edits an archive may declare (refused before any allocation).
const MAX_COUNT: usize = 1 << 20;
/// Longest id.
const MAX_ID: usize = 1024;

/// A modification as archived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedModification {
    /// Its persistent id.
    pub id: String,
    /// The persistent id of its source.
    pub source: String,
    /// Its edits.
    pub edits: Vec<Edit>,
}

/// The content of an archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Archive {
    /// Persistent ids of the sources.
    pub sources: Vec<String>,
    /// The modifications.
    pub modifications: Vec<ArchivedModification>,
}

/// Why an archive could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArchiveError {
    /// Too short, or a count promises more than there is.
    Truncated,
    /// Does not start with the magic.
    BadMagic,
    /// A version this plug-in does not know.
    BadVersion(u32),
    /// The checksum does not match.
    BadChecksum,
    /// A count or an id length over the limit.
    OverLimit,
    /// An id that is not text.
    BadText,
}

impl std::fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Truncated => write!(f, "the archive is truncated"),
            Self::BadMagic => write!(f, "not an archive of this plug-in"),
            Self::BadVersion(v) => write!(f, "archive version {v} is not known"),
            Self::BadChecksum => write!(f, "the archive is damaged (checksum)"),
            Self::OverLimit => write!(f, "the archive declares more than it may"),
            Self::BadText => write!(f, "an id in the archive is not text"),
        }
    }
}

impl std::error::Error for ArchiveError {}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    let len = u16::try_from(s.len().min(MAX_ID)).unwrap_or(0);
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(&s.as_bytes()[..usize::from(len)]);
}

/// Writes an archive in `version` (1 or 2; any other writes 2).
pub fn encode(archive: &Archive, version: u32) -> Vec<u8> {
    let version: u32 = if version == 1 { 1 } else { 2 };
    let mut out = Vec::new();
    out.extend_from_slice(b"ATRA");
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(archive.sources.len())
            .unwrap_or(0)
            .to_le_bytes(),
    );
    for s in &archive.sources {
        put_str(&mut out, s);
    }
    out.extend_from_slice(
        &u32::try_from(archive.modifications.len())
            .unwrap_or(0)
            .to_le_bytes(),
    );
    for m in &archive.modifications {
        put_str(&mut out, &m.id);
        put_str(&mut out, &m.source);
        out.extend_from_slice(&u32::try_from(m.edits.len()).unwrap_or(0).to_le_bytes());
        for e in &m.edits {
            out.extend_from_slice(&e.start.to_le_bytes());
            out.extend_from_slice(&e.end.to_le_bytes());
            out.extend_from_slice(&e.gain_q15.to_le_bytes());
            if version >= 2 {
                out.push(u8::from(e.flip));
            }
        }
    }
    let sum = fnv(&out);
    out.extend_from_slice(&sum.to_le_bytes());
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ArchiveError> {
        let end = self.at.checked_add(n).ok_or(ArchiveError::Truncated)?;
        let s = self
            .bytes
            .get(self.at..end)
            .ok_or(ArchiveError::Truncated)?;
        self.at = end;
        Ok(s)
    }

    fn u32(&mut self) -> Result<u32, ArchiveError> {
        let b: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| ArchiveError::Truncated)?;
        Ok(u32::from_le_bytes(b))
    }

    fn u64(&mut self) -> Result<u64, ArchiveError> {
        let b: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| ArchiveError::Truncated)?;
        Ok(u64::from_le_bytes(b))
    }

    fn count(&mut self, min_each: usize) -> Result<usize, ArchiveError> {
        let n = self.u32()? as usize;
        if n > MAX_COUNT {
            return Err(ArchiveError::OverLimit);
        }
        // A count that promises more bytes than remain is refused before anything is reserved.
        if n.checked_mul(min_each)
            .is_none_or(|b| b > self.bytes.len() - self.at)
        {
            return Err(ArchiveError::Truncated);
        }
        Ok(n)
    }

    fn string(&mut self) -> Result<String, ArchiveError> {
        let b: [u8; 2] = self
            .take(2)?
            .try_into()
            .map_err(|_| ArchiveError::Truncated)?;
        let len = usize::from(u16::from_le_bytes(b));
        if len > MAX_ID {
            return Err(ArchiveError::OverLimit);
        }
        String::from_utf8(self.take(len)?.to_vec()).map_err(|_| ArchiveError::BadText)
    }
}

/// Reads an archive; the version it was written in comes with it.
pub fn decode(bytes: &[u8]) -> Result<(Archive, u32), ArchiveError> {
    if bytes.len() < 8 + 8 {
        return Err(ArchiveError::Truncated);
    }
    if &bytes[..4] != b"ATRA" {
        return Err(ArchiveError::BadMagic);
    }
    let (body, tail) = bytes.split_at(bytes.len() - 8);
    let mut sum = [0u8; 8];
    sum.copy_from_slice(tail);
    if fnv(body) != u64::from_le_bytes(sum) {
        return Err(ArchiveError::BadChecksum);
    }
    let mut r = Reader { bytes: body, at: 4 };
    let version = r.u32()?;
    if version != 1 && version != 2 {
        return Err(ArchiveError::BadVersion(version));
    }
    let mut archive = Archive::default();
    for _ in 0..r.count(2)? {
        archive.sources.push(r.string()?);
    }
    let edit_len = if version >= 2 { 21 } else { 20 };
    for _ in 0..r.count(2 + 2 + 4)? {
        let id = r.string()?;
        let source = r.string()?;
        let mut edits = Vec::new();
        for _ in 0..r.count(edit_len)? {
            let start = r.u64()?;
            let end = r.u64()?;
            let gain_q15 = r.u32()?;
            let flip = if version >= 2 {
                r.take(1)?[0] != 0
            } else {
                false
            };
            edits.push(Edit {
                start,
                end,
                gain_q15,
                flip,
            });
        }
        archive
            .modifications
            .push(ArchivedModification { id, source, edits });
    }
    if r.at != body.len() {
        return Err(ArchiveError::OverLimit);
    }
    Ok((archive, version))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::UNITY_Q15;

    fn sample() -> Archive {
        Archive {
            sources: vec!["src-a".into(), "src-b".into()],
            modifications: vec![
                ArchivedModification {
                    id: "mod-1".into(),
                    source: "src-a".into(),
                    edits: vec![
                        Edit {
                            start: 10,
                            end: 99,
                            gain_q15: 16_384,
                            flip: true,
                        },
                        Edit {
                            start: 0,
                            end: 1,
                            gain_q15: UNITY_Q15,
                            flip: false,
                        },
                    ],
                },
                ArchivedModification {
                    id: "mod-2".into(),
                    source: "src-b".into(),
                    edits: vec![],
                },
            ],
        }
    }

    #[test]
    fn round_trips_in_the_current_version() {
        let bytes = encode(&sample(), 2);
        let (back, version) = decode(&bytes).expect("decodes");
        assert_eq!(version, 2);
        assert_eq!(back, sample());
    }

    #[test]
    fn the_older_version_drops_the_inversion_flag() {
        let bytes = encode(&sample(), 1);
        let (back, version) = decode(&bytes).expect("decodes");
        assert_eq!(version, 1);
        let mut expected = sample();
        for m in &mut expected.modifications {
            for e in &mut m.edits {
                e.flip = false;
            }
        }
        assert_eq!(back, expected);
    }

    #[test]
    fn a_damaged_archive_is_refused_cleanly() {
        let bytes = encode(&sample(), 2);
        // Every single flipped bit is caught (by the checksum or by the framing).
        for i in 0..bytes.len() {
            let mut bad = bytes.clone();
            bad[i] ^= 0x01;
            assert!(decode(&bad).is_err(), "bit flip at byte {i} was accepted");
        }
        // Every truncation is caught.
        for n in 0..bytes.len() {
            assert!(
                decode(&bytes[..n]).is_err(),
                "truncation to {n} was accepted"
            );
        }
        assert_eq!(decode(b"").unwrap_err(), ArchiveError::Truncated);
        assert_eq!(decode(&[0u8; 32]).unwrap_err(), ArchiveError::BadMagic);
    }

    #[test]
    fn a_huge_count_is_refused_before_it_allocates() {
        let mut body = b"ATRA".to_vec();
        body.extend_from_slice(&2u32.to_le_bytes());
        body.extend_from_slice(&u32::MAX.to_le_bytes());
        let sum = fnv(&body);
        body.extend_from_slice(&sum.to_le_bytes());
        assert_eq!(decode(&body).unwrap_err(), ArchiveError::OverLimit);
    }

    #[test]
    fn an_unknown_version_is_named() {
        let mut body = b"ATRA".to_vec();
        body.extend_from_slice(&9u32.to_le_bytes());
        let sum = fnv(&body);
        body.extend_from_slice(&sum.to_le_bytes());
        assert_eq!(decode(&body).unwrap_err(), ArchiveError::BadVersion(9));
    }
}
