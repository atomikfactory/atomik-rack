//! The `X15_FILE` container of Reason 12 to 14 songs: a small sector file system.
//!
//! Layout (all integers big-endian):
//!
//! | Offset | Field |
//! |---|---|
//! | 0x00 | magic `X15_FILE` |
//! | 0x08 | u32 sector size |
//! | 0x0C | u32 next generation number |
//! | 0x10 | slot A: u64 generation, u64 directory sector, u16 check |
//! | 0x22 | slot B: the same |
//! | 0x34 | sector `n` starts at `0x34 + n * sector_size` |
//!
//! The two slots are written alternately; the one with the higher generation is the live save
//! and older saves stay in the file. A directory sector holds `u64 next directory sector`
//! (all ones for none), `u32 stream count`, then per stream `u32 id, u64 byte length, u64 sector
//! count, sector numbers`, every stream after the first preceded by the marker `C0 CA C0 1A`.
//! A stream's bytes are its sectors in order, cut to its length. Stream 1 is the song; the
//! others hold audio (see [`crate::reason`]).

use crate::{Error, Result, bad};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAGIC: &[u8; 8] = b"X15_FILE";
const HEADER: u64 = 0x34;
const STREAM_MARK: [u8; 4] = [0xC0, 0xCA, 0xC0, 0x1A];
/// The most directory sectors followed (a loop in the chain stops here).
const MAX_DIR_SECTORS: usize = 64;
/// The most streams a song may hold.
const MAX_STREAMS: usize = 100_000;

/// One stream of the container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stream {
    /// Stream id (1 is the song).
    pub id: u32,
    /// Length in bytes.
    pub len: u64,
    /// The sectors holding it, in order.
    pub sectors: Vec<u64>,
}

/// An open container: the live generation's streams.
#[derive(Debug)]
pub struct Container {
    file: File,
    file_len: u64,
    sector: u64,
    /// The live generation.
    pub generation: u64,
    /// The streams of the live generation, in directory order.
    pub streams: Vec<Stream>,
}

/// True when `head` (the first bytes of a file) starts like an `X15_FILE` container.
pub fn sniff(head: &[u8]) -> bool {
    head.starts_with(MAGIC)
}

impl Container {
    /// Opens the container at `path` and reads the live generation's directory.
    ///
    /// # Errors
    /// [`Error::Unsupported`] for another kind of file, [`Error::Format`] for a damaged one.
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path)?;
        Self::from_file(file)
    }

    /// [`Self::open`] for a file already open.
    ///
    /// # Errors
    /// As [`Self::open`].
    pub fn from_file(mut file: File) -> Result<Self> {
        let file_len = file.metadata()?.len();
        let mut head = [0u8; HEADER as usize];
        if file_len < HEADER {
            return Err(Error::Unsupported("too short for a Reason song".into()));
        }
        file.read_exact(&mut head)?;
        if !sniff(&head) {
            return Err(Error::Unsupported(
                "not a Reason 12, 13 or 14 song (no X15 container)".into(),
            ));
        }
        let sector = u64::from(be32(&head[8..12]));
        if !(512..=(1 << 26)).contains(&sector) || !sector.is_power_of_two() {
            return bad(format!("sector size {sector}"));
        }
        let slots = [
            (be64(&head[0x10..0x18]), be64(&head[0x18..0x20])),
            (be64(&head[0x22..0x2A]), be64(&head[0x2A..0x32])),
        ];
        let mut c = Self {
            file,
            file_len,
            sector,
            generation: 0,
            streams: Vec::new(),
        };
        // The newest generation whose directory reads; an older one when the newest is damaged
        // (a save that was cut off).
        let mut order = slots;
        order.sort_by_key(|&(generation, _)| std::cmp::Reverse(generation));
        let mut last_err = None;
        for (generation, dir) in order {
            match c.read_directory(dir) {
                Ok(streams) => {
                    c.generation = generation;
                    c.streams = streams;
                    return Ok(c);
                }
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| Error::Format("no directory".into())))
    }

    /// The sector count of the file.
    fn sector_count(&self) -> u64 {
        (self.file_len.saturating_sub(HEADER)).div_ceil(self.sector)
    }

    fn read_sector(&mut self, n: u64) -> Result<Vec<u8>> {
        if n >= self.sector_count() {
            return bad(format!("sector {n} is past the end of the file"));
        }
        let start = HEADER + n * self.sector;
        let len = self.sector.min(self.file_len - start);
        let mut buf =
            vec![0u8; usize::try_from(len).map_err(|_| Error::TooLarge("sector".into()))?];
        self.file.seek(SeekFrom::Start(start))?;
        self.file.read_exact(&mut buf)?;
        Ok(buf)
    }

    fn read_directory(&mut self, first: u64) -> Result<Vec<Stream>> {
        let mut streams = Vec::new();
        let mut next = first;
        for _ in 0..MAX_DIR_SECTORS {
            let d = self.read_sector(next)?;
            let mut r = Reader::new(&d);
            let following = r.u64()?;
            let count = r.u32()? as usize;
            if streams.len() + count > MAX_STREAMS {
                return Err(Error::TooLarge(format!("{count} streams")));
            }
            for i in 0..count {
                if i > 0 && r.take(4)? != STREAM_MARK {
                    return bad(format!("stream {i}: no stream marker"));
                }
                let id = r.u32()?;
                let len = r.u64()?;
                let n = r.u64()?;
                let max_sectors = self.sector_count();
                if n > max_sectors || len > n.saturating_mul(self.sector) {
                    return bad(format!("stream {id}: {len} bytes in {n} sectors"));
                }
                let mut sectors = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    let s = r.u64()?;
                    if s >= max_sectors {
                        return bad(format!("stream {id}: sector {s} past the end"));
                    }
                    sectors.push(s);
                }
                streams.push(Stream { id, len, sectors });
            }
            if following == u64::MAX {
                return Ok(streams);
            }
            next = following;
        }
        bad("the directory chain does not end")
    }

    /// The stream with `id`.
    pub fn stream(&self, id: u32) -> Option<&Stream> {
        self.streams.iter().find(|s| s.id == id)
    }

    /// Reads `len` bytes of `stream` from byte `offset` (cut at the stream end).
    ///
    /// # Errors
    /// I/O errors, or a request over `limit` bytes.
    pub fn read(&mut self, stream: &Stream, offset: u64, len: u64, limit: u64) -> Result<Vec<u8>> {
        let end = stream.len.min(offset.saturating_add(len));
        if offset >= end {
            return Ok(Vec::new());
        }
        let want = end - offset;
        if want > limit {
            return Err(Error::TooLarge(format!(
                "stream {} needs {want} bytes, the limit is {limit}",
                stream.id
            )));
        }
        let mut out = Vec::with_capacity(want as usize);
        let mut pos = offset;
        while pos < end {
            let index = (pos / self.sector) as usize;
            let within = pos % self.sector;
            let take = (self.sector - within).min(end - pos);
            let sector = *stream
                .sectors
                .get(index)
                .ok_or_else(|| Error::Format(format!("stream {} is short", stream.id)))?;
            let start = HEADER + sector * self.sector + within;
            if start + take > self.file_len {
                return bad(format!(
                    "stream {} runs past the end of the file",
                    stream.id
                ));
            }
            self.file.seek(SeekFrom::Start(start))?;
            let at = out.len();
            out.resize(at + take as usize, 0);
            self.file.read_exact(&mut out[at..])?;
            pos += take;
        }
        Ok(out)
    }

    /// Reads all of `stream` (at most `limit` bytes).
    ///
    /// # Errors
    /// As [`Self::read`].
    pub fn read_all(&mut self, stream: &Stream, limit: u64) -> Result<Vec<u8>> {
        self.read(stream, 0, stream.len, limit)
    }
}

/// A bounds-checked big-endian reader over a byte slice.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// A reader at the start of `data`.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    /// A reader at `pos` of `data`.
    pub fn at(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    /// The position.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The next `n` bytes.
    ///
    /// # Errors
    /// [`Error::Format`] past the end.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or_else(|| Error::Format(format!("{n} bytes wanted at {}", self.pos)))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    /// Skips `n` bytes.
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn skip(&mut self, n: usize) -> Result<()> {
        self.take(n).map(|_| ())
    }

    /// A byte.
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    /// A big-endian u32.
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn u32(&mut self) -> Result<u32> {
        Ok(be32(self.take(4)?))
    }

    /// A big-endian i32.
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn i32(&mut self) -> Result<i32> {
        Ok(be32(self.take(4)?) as i32)
    }

    /// A big-endian u64.
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn u64(&mut self) -> Result<u64> {
        Ok(be64(self.take(8)?))
    }

    /// A string: u32 length, then that many bytes (Latin-1, trailing NULs dropped).
    ///
    /// # Errors
    /// As [`Self::take`].
    pub fn pstr(&mut self) -> Result<String> {
        let n = self.u32()? as usize;
        let b = self.take(n)?;
        let b = b.split(|&c| c == 0).next().unwrap_or(b);
        Ok(b.iter().map(|&c| char::from(c)).collect())
    }

    /// A variable-length quantity: 7 bits a byte, high bit set on all but the last, at most 5
    /// bytes, read as a 32-bit two's complement value when `signed`.
    ///
    /// # Errors
    /// As [`Self::take`], or a quantity longer than 5 bytes.
    pub fn varint(&mut self, signed: bool) -> Result<i64> {
        let mut v: u64 = 0;
        for _ in 0..5 {
            let c = self.u8()?;
            v = (v << 7) | u64::from(c & 0x7F);
            if c & 0x80 == 0 {
                let v = v & 0xFFFF_FFFF;
                return Ok(if signed {
                    i64::from(v as u32 as i32)
                } else {
                    v as i64
                });
            }
        }
        bad(format!("variable-length number too long at {}", self.pos))
    }
}

/// Big-endian u32 of the first four bytes (callers pass exactly four).
pub(crate) fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// Big-endian u64 of the first eight bytes (callers pass exactly eight).
pub(crate) fn be64(b: &[u8]) -> u64 {
    u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints_read_like_the_song_writes_them() {
        let mut r = Reader::new(&[0xF8, 0x00, 0x00, 0x83, 0xE0, 0x00]);
        assert_eq!(r.varint(false).unwrap(), 15_360);
        assert_eq!(r.varint(false).unwrap(), 0);
        assert_eq!(r.varint(false).unwrap(), 61_440);
        // -551, as an automation point before its clip start writes it.
        let mut r = Reader::new(&[0x8F, 0xFF, 0xFF, 0xFB, 0x59]);
        assert_eq!(r.varint(true).unwrap(), -551);
        let mut r = Reader::new(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]);
        assert!(r.varint(false).is_err());
    }

    #[test]
    fn reads_past_the_end_are_errors() {
        let mut r = Reader::new(&[0, 0, 0, 9, b'a']);
        assert!(r.pstr().is_err());
        let mut r = Reader::new(&[1, 2]);
        assert!(r.u32().is_err());
    }
}
