//! A small zip reader for `.dawproject` files, which are zip archives of `project.xml`, the
//! audio and the plugin states.
//!
//! Only what that needs: the central directory, stored and deflated entries, no encryption, no
//! multi-disk archives and no zip64 (an archive past 4 GiB or 65535 entries is refused with a
//! plain message). The central directory is the authority for names and sizes. Nothing is ever
//! extracted to disk: entries are read into memory through a size cap, so an entry that claims to
//! be small and inflates to gigabytes is refused when it passes the cap, and a name is only used
//! to look an entry up, after [`safe_name`] has refused anything that could climb out of the
//! archive.

use crate::{Error, Result, bad};
use flate2::read::DeflateDecoder;
use std::io::{Read, Seek, SeekFrom};

const EOCD: [u8; 4] = [b'P', b'K', 5, 6];
const CENTRAL: [u8; 4] = [b'P', b'K', 1, 2];
const LOCAL: [u8; 4] = [b'P', b'K', 3, 4];
/// Largest central directory the reader holds, in bytes.
const MAX_DIRECTORY: u64 = 64 << 20;

fn u16_at(d: &[u8], p: usize) -> Option<u16> {
    let b = d.get(p..p.checked_add(2)?)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(d: &[u8], p: usize) -> Option<u32> {
    let b = d.get(p..p.checked_add(4)?)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// An entry name made safe: `/` separators, no leading slash, no drive letter, no empty, `.` or
/// `..` component. `None` for a name that cannot be used (it is never looked up or matched).
pub(crate) fn safe_name(name: &str) -> Option<String> {
    let n = name.replace('\\', "/");
    if n.is_empty() || n.starts_with('/') || n.as_bytes().get(1) == Some(&b':') || n.contains('\0')
    {
        return None;
    }
    let trimmed = n.strip_suffix('/').unwrap_or(&n);
    if trimmed
        .split('/')
        .any(|c| c.is_empty() || c == "." || c == "..")
    {
        return None;
    }
    Some(n)
}

/// One entry of the central directory.
#[derive(Debug, Clone)]
struct Entry {
    /// The name as [`safe_name`] makes it; `None` for an unsafe name.
    name: Option<String>,
    method: u16,
    compressed: u64,
    size: u64,
    local: u64,
}

/// An open archive.
#[derive(Debug)]
pub(crate) struct Archive<R> {
    reader: R,
    len: u64,
    entries: Vec<Entry>,
}

impl<R: Read + Seek> Archive<R> {
    /// Reads the central directory of the archive in `reader`, at most `max_entries` entries.
    pub(crate) fn new(mut reader: R, max_entries: usize) -> Result<Self> {
        let len = reader.seek(SeekFrom::End(0))?;
        let tail_len = len.min(22 + 65_535);
        reader.seek(SeekFrom::Start(len - tail_len))?;
        let mut tail = vec![0u8; tail_len as usize];
        reader.read_exact(&mut tail)?;
        let eocd = tail
            .len()
            .checked_sub(22)
            .and_then(|last| (0..=last).rev().find(|&p| tail[p..p + 4] == EOCD))
            .ok_or_else(|| Error::Unsupported("this is not a zip file".into()))?;
        let damaged = || Error::Format("the zip directory is damaged".into());
        let disk = u16_at(&tail, eocd + 4).ok_or_else(damaged)?;
        let count = u16_at(&tail, eocd + 10).ok_or_else(damaged)?;
        let dir_size = u32_at(&tail, eocd + 12).ok_or_else(damaged)?;
        let dir_at = u32_at(&tail, eocd + 16).ok_or_else(damaged)?;
        if disk != 0 {
            return Err(Error::Unsupported("a zip split over several disks".into()));
        }
        if count == u16::MAX || dir_size == u32::MAX || dir_at == u32::MAX {
            return Err(Error::Unsupported(
                "a zip64 archive (a project over 4 GiB or with 65535 files)".into(),
            ));
        }
        if usize::from(count) > max_entries {
            return Err(Error::TooLarge(format!(
                "{count} files in the archive (the limit is {max_entries})"
            )));
        }
        if u64::from(dir_size) > MAX_DIRECTORY || u64::from(dir_at) + u64::from(dir_size) > len {
            return bad("the zip directory is damaged");
        }
        reader.seek(SeekFrom::Start(u64::from(dir_at)))?;
        let mut dir = vec![0u8; dir_size as usize];
        reader.read_exact(&mut dir)?;
        let mut entries = Vec::with_capacity(usize::from(count));
        let mut p = 0usize;
        for _ in 0..count {
            if dir.get(p..p + 4) != Some(&CENTRAL[..]) {
                return Err(damaged());
            }
            let flags = u16_at(&dir, p + 8).ok_or_else(damaged)?;
            let method = u16_at(&dir, p + 10).ok_or_else(damaged)?;
            let compressed = u32_at(&dir, p + 20).ok_or_else(damaged)?;
            let size = u32_at(&dir, p + 24).ok_or_else(damaged)?;
            let name_len = usize::from(u16_at(&dir, p + 28).ok_or_else(damaged)?);
            let extra_len = usize::from(u16_at(&dir, p + 30).ok_or_else(damaged)?);
            let comment_len = usize::from(u16_at(&dir, p + 32).ok_or_else(damaged)?);
            let local = u32_at(&dir, p + 42).ok_or_else(damaged)?;
            let raw = dir.get(p + 46..p + 46 + name_len).ok_or_else(damaged)?;
            // Encrypted entries are never usable: they have no name to match.
            let name = if flags & 1 == 0 {
                safe_name(&String::from_utf8_lossy(raw))
            } else {
                None
            };
            entries.push(Entry {
                name,
                method,
                compressed: u64::from(compressed),
                size: u64::from(size),
                local: u64::from(local),
            });
            p += 46 + name_len + extra_len + comment_len;
        }
        Ok(Self {
            reader,
            len,
            entries,
        })
    }

    /// The index of the entry called `name` (already safe): an exact match first, else one that
    /// differs only in case.
    pub(crate) fn find(&self, name: &str) -> Option<usize> {
        let exact = self
            .entries
            .iter()
            .position(|e| e.name.as_deref() == Some(name));
        exact.or_else(|| {
            self.entries.iter().position(|e| {
                e.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        })
    }

    /// The contents of entry `index`, refused when it is over `cap` bytes.
    ///
    /// # Errors
    /// [`Error::TooLarge`] past the cap, [`Error::Format`] for a damaged entry,
    /// [`Error::Unsupported`] for a compression method other than stored or deflate.
    pub(crate) fn read(&mut self, index: usize, cap: u64) -> Result<Vec<u8>> {
        let e = self
            .entries
            .get(index)
            .cloned()
            .ok_or_else(|| Error::Format("no such file in the archive".into()))?;
        let name = e.name.clone().unwrap_or_default();
        if e.size > cap {
            return Err(Error::TooLarge(format!(
                "{name} is {} bytes (the limit is {cap})",
                e.size
            )));
        }
        let damaged = || Error::Format(format!("{name} is damaged in the archive"));
        let mut head = [0u8; 30];
        self.reader.seek(SeekFrom::Start(e.local))?;
        self.reader.read_exact(&mut head).map_err(|_| damaged())?;
        if head[0..4] != LOCAL {
            return Err(damaged());
        }
        let name_len = u64::from(u16_at(&head, 26).ok_or_else(damaged)?);
        let extra_len = u64::from(u16_at(&head, 28).ok_or_else(damaged)?);
        let start = e.local + 30 + name_len + extra_len;
        if start
            .checked_add(e.compressed)
            .is_none_or(|end| end > self.len)
        {
            return Err(damaged());
        }
        self.reader.seek(SeekFrom::Start(start))?;
        let packed = (&mut self.reader).take(e.compressed);
        let mut out = Vec::new();
        match e.method {
            0 => {
                if e.compressed != e.size {
                    return Err(damaged());
                }
                packed.take(e.size).read_to_end(&mut out)?;
            }
            8 => {
                DeflateDecoder::new(packed)
                    .take(e.size + 1)
                    .read_to_end(&mut out)
                    .map_err(|_| damaged())?;
            }
            m => {
                return Err(Error::Unsupported(format!(
                    "{name} uses compression method {m}"
                )));
            }
        }
        if out.len() as u64 != e.size {
            return Err(damaged());
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::stored_zip;
    use std::io::Cursor;

    #[test]
    fn stored_entries_read_back() {
        let z = stored_zip(&[("a.txt", b"hello"), ("dir/b.bin", &[1, 2, 3])]);
        let mut a = Archive::new(Cursor::new(z), 10).unwrap();
        let i = a.find("a.txt").unwrap();
        assert_eq!(a.read(i, 100).unwrap(), b"hello");
        let i = a.find("DIR/B.BIN").unwrap();
        assert_eq!(a.read(i, 100).unwrap(), [1, 2, 3]);
        assert!(a.find("c").is_none());
    }

    #[test]
    fn deflated_entries_read_back_within_the_cap() {
        use flate2::{Compression, write::DeflateEncoder};
        use std::io::Write;
        let data = vec![7u8; 10_000];
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&data).unwrap();
        let packed = enc.finish().unwrap();
        // Hand-make one deflated entry.
        let mut z = stored_zip(&[("x", &packed)]);
        // Entry method 8 and the real uncompressed size, in both headers.
        let size = (data.len() as u32).to_le_bytes();
        z[8] = 8;
        z[22..26].copy_from_slice(&size);
        let dir = z.windows(4).position(|w| w == CENTRAL).unwrap();
        z[dir + 10] = 8;
        z[dir + 24..dir + 28].copy_from_slice(&size);
        let mut a = Archive::new(Cursor::new(z), 10).unwrap();
        let i = a.find("x").unwrap();
        assert_eq!(a.read(i, 20_000).unwrap(), data);
        assert!(matches!(a.read(i, 100), Err(Error::TooLarge(_))));
    }

    #[test]
    fn unsafe_names_never_match() {
        for n in ["../x", "/abs", "a/../b", "C:/x", "a//b", "", "./x"] {
            assert!(safe_name(n).is_none(), "{n}");
        }
        assert_eq!(safe_name("a\\b/c.wav").as_deref(), Some("a/b/c.wav"));
        let z = stored_zip(&[("../evil", b"x"), ("ok", b"y")]);
        let a = Archive::new(Cursor::new(z), 10).unwrap();
        assert!(a.find("../evil").is_none());
        assert!(a.find("ok").is_some());
    }

    #[test]
    fn damaged_and_oversized_archives_are_errors() {
        assert!(Archive::new(Cursor::new(Vec::new()), 10).is_err());
        assert!(Archive::new(Cursor::new(b"PK\x03\x04 junk".to_vec()), 10).is_err());
        let z = stored_zip(&[("a", b"1"), ("b", b"2")]);
        assert!(matches!(
            Archive::new(Cursor::new(z.clone()), 1),
            Err(Error::TooLarge(_))
        ));
        // Every truncation is an error or a clean read, never a panic.
        for n in 0..z.len() {
            let _ = Archive::new(Cursor::new(z[..n].to_vec()), 10);
        }
    }
}
