//! A reader for the TensorFlow 1 checkpoint of the Spleeter models: the `.tar.gz` Deezer
//! publishes holds `model.index` (a LevelDB-style table that maps each variable name to its type,
//! shape and the place of its bytes) and `model.data-00000-of-00001` (the raw little-endian
//! values). Only what the four U-Nets need is read: `float32` variables, one shard, no slices.
//!
//! The reader never trusts the file: every offset, size and count is checked against the data
//! that is there, and a damaged or unexpected file is an error, not a panic.

use flate2::read::GzDecoder;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;

/// The name of the index member of the archive.
const INDEX_NAME: &str = "model.index";
/// The name of the data member of the archive.
const DATA_NAME: &str = "model.data-00000-of-00001";
/// The most bytes the reader takes from one member of the archive (the data file is 157 MB).
const MAX_MEMBER: u64 = 1 << 30;
/// The last 8 bytes of a LevelDB table.
const TABLE_MAGIC: u64 = 0xdb47_7524_8b80_fb57;
/// TensorFlow's `DT_FLOAT`.
const DT_FLOAT: u64 = 1;

/// Why a checkpoint could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CheckpointError {
    /// The archive or a file could not be read.
    #[error("cannot read the model file: {0}")]
    Io(String),
    /// The archive has no such member.
    #[error("the archive has no {0}")]
    MissingMember(&'static str),
    /// The index is not a table this reader understands.
    #[error("the model index is damaged: {0}")]
    BadIndex(String),
    /// The checkpoint uses something this reader does not handle.
    #[error("the model uses something unsupported: {0}")]
    Unsupported(String),
    /// A variable is not in the checkpoint.
    #[error("the model has no variable {0}")]
    MissingTensor(String),
    /// A variable has another type or shape than the network needs.
    #[error("the variable {name} is {found}, expected {expected}")]
    Mismatch {
        /// The variable.
        name: String,
        /// What it is.
        found: String,
        /// What the network needs.
        expected: String,
    },
}

/// A `float32` variable: its shape and its values (row-major, as TensorFlow stores them).
#[derive(Debug, Clone, PartialEq)]
pub struct Tensor32 {
    /// The size of each axis.
    pub shape: Vec<usize>,
    /// The values.
    pub data: Vec<f32>,
}

#[derive(Debug, Clone)]
struct Entry {
    dtype: u64,
    shape: Vec<usize>,
    offset: usize,
    size: usize,
}

/// The variables of a checkpoint, with their bytes.
#[derive(Debug, Clone)]
pub struct Checkpoint {
    entries: BTreeMap<String, Entry>,
    data: Vec<u8>,
}

/// A cursor over bytes that never reads past the end.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }

    fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }

    fn varint(&mut self) -> Result<u64, CheckpointError> {
        let mut value = 0u64;
        for shift in (0..70).step_by(7) {
            let byte = *self
                .bytes
                .get(self.at)
                .ok_or_else(|| bad("a number runs past the end"))?;
            self.at += 1;
            if shift < 64 {
                value |= u64::from(byte & 0x7f) << shift;
            }
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(bad("a number is too long"))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], CheckpointError> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.bytes.len())
            .ok_or_else(|| bad("a field runs past the end"))?;
        let out = &self.bytes[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn size(&mut self) -> Result<usize, CheckpointError> {
        usize::try_from(self.varint()?).map_err(|_| bad("a size is too big"))
    }
}

fn bad(why: &str) -> CheckpointError {
    CheckpointError::BadIndex(why.to_owned())
}

/// One field of a protocol buffer message.
enum Field<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
}

/// The fields of a protocol buffer message, as (number, value). Fixed-size fields are skipped.
fn fields(message: &[u8]) -> Result<Vec<(u64, Field<'_>)>, CheckpointError> {
    let mut cur = Cursor::new(message);
    let mut out = Vec::new();
    while !cur.done() {
        let tag = cur.varint()?;
        let number = tag >> 3;
        match tag & 7 {
            0 => out.push((number, Field::Varint(cur.varint()?))),
            1 => {
                cur.take(8)?;
            }
            2 => {
                let n = cur.size()?;
                out.push((number, Field::Bytes(cur.take(n)?)));
            }
            5 => {
                cur.take(4)?;
            }
            other => return Err(bad(&format!("a field of wire type {other}"))),
        }
    }
    Ok(out)
}

/// One entry of a table block: its key and its value.
type KeyValue = (Vec<u8>, Vec<u8>);

/// The entries of one block of the table.
fn block_entries(block: &[u8]) -> Result<Vec<KeyValue>, CheckpointError> {
    if block.len() < 4 {
        return Err(bad("a block is too short"));
    }
    let (body, tail) = block.split_at(block.len() - 4);
    let restarts = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]) as usize;
    let end = restarts
        .checked_mul(4)
        .and_then(|r| body.len().checked_sub(r))
        .ok_or_else(|| bad("a block has more restart points than room"))?;
    let mut cur = Cursor::new(&body[..end]);
    let mut key: Vec<u8> = Vec::new();
    let mut out = Vec::new();
    while !cur.done() {
        let shared = cur.size()?;
        let fresh = cur.size()?;
        let value_len = cur.size()?;
        if shared > key.len() {
            return Err(bad("a key shares more than the previous one has"));
        }
        key.truncate(shared);
        key.extend_from_slice(cur.take(fresh)?);
        out.push((key.clone(), cur.take(value_len)?.to_vec()));
    }
    Ok(out)
}

/// The bytes of the block a handle (offset, size) points to; the table does not compress them.
fn read_block(file: &[u8], offset: usize, size: usize) -> Result<&[u8], CheckpointError> {
    let end = offset
        .checked_add(size)
        .ok_or_else(|| bad("a block handle overflows"))?;
    let kind = *file
        .get(end)
        .ok_or_else(|| bad("a block runs past the end of the file"))?;
    if kind != 0 {
        return Err(CheckpointError::Unsupported(
            "the index table is compressed".to_owned(),
        ));
    }
    file.get(offset..end)
        .ok_or_else(|| bad("a block runs past the end of the file"))
}

impl Checkpoint {
    /// Reads the checkpoint from the `.tar.gz` file.
    ///
    /// # Errors
    /// The file cannot be read, is not a gzip of a tar archive, lacks the index or the data, or
    /// the index is damaged.
    pub fn open(path: &Path) -> Result<Self, CheckpointError> {
        let file = std::fs::File::open(path).map_err(|e| CheckpointError::Io(e.to_string()))?;
        Self::from_tar_gz(std::io::BufReader::with_capacity(1 << 20, file))
    }

    /// Reads the checkpoint from the bytes of a `.tar.gz`.
    ///
    /// # Errors
    /// As [`Checkpoint::open`].
    pub fn from_tar_gz(reader: impl Read) -> Result<Self, CheckpointError> {
        let mut index: Option<Vec<u8>> = None;
        let mut data: Option<Vec<u8>> = None;
        read_tar(GzDecoder::new(reader), &mut |name, body| {
            match name {
                INDEX_NAME => index = Some(body),
                DATA_NAME => data = Some(body),
                _ => {}
            }
            index.is_some() && data.is_some()
        })?;
        Self::from_parts(
            &index.ok_or(CheckpointError::MissingMember(INDEX_NAME))?,
            data.ok_or(CheckpointError::MissingMember(DATA_NAME))?,
        )
    }

    /// Builds the checkpoint from the contents of the index and of the data file.
    ///
    /// # Errors
    /// The index is damaged or describes something unsupported.
    pub fn from_parts(index: &[u8], data: Vec<u8>) -> Result<Self, CheckpointError> {
        let footer_at = index
            .len()
            .checked_sub(48)
            .ok_or_else(|| bad("the file is shorter than a table footer"))?;
        let footer = &index[footer_at..];
        let magic = u64::from_le_bytes(footer[40..48].try_into().unwrap_or([0; 8]));
        if magic != TABLE_MAGIC {
            return Err(bad("it is not a table (wrong magic number)"));
        }
        let mut cur = Cursor::new(&footer[..40]);
        // The handle of the meta index (not used), then the handle of the index block.
        let (_, _) = (cur.size()?, cur.size()?);
        let (index_offset, index_size) = (cur.size()?, cur.size()?);
        let mut entries = BTreeMap::new();
        for (_, handle) in block_entries(read_block(index, index_offset, index_size)?)? {
            let mut h = Cursor::new(&handle);
            let (offset, size) = (h.size()?, h.size()?);
            for (key, value) in block_entries(read_block(index, offset, size)?)? {
                if key.is_empty() {
                    check_header(&value)?;
                    continue;
                }
                let name = String::from_utf8(key).map_err(|_| bad("a name is not text"))?;
                entries.insert(name, entry(&value, data.len())?);
            }
        }
        Ok(Self { entries, data })
    }

    /// The names of the variables, in order.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// The shape of a variable, if it is there.
    pub fn shape(&self, name: &str) -> Option<&[usize]> {
        self.entries.get(name).map(|e| e.shape.as_slice())
    }

    /// A `float32` variable.
    ///
    /// # Errors
    /// The variable is missing, is not `float32`, or its bytes do not match its shape.
    pub fn tensor(&self, name: &str) -> Result<Tensor32, CheckpointError> {
        let e = self
            .entries
            .get(name)
            .ok_or_else(|| CheckpointError::MissingTensor(name.to_owned()))?;
        if e.dtype != DT_FLOAT {
            return Err(CheckpointError::Mismatch {
                name: name.to_owned(),
                found: format!("of type {}", e.dtype),
                expected: "float32".to_owned(),
            });
        }
        let count: usize = e.shape.iter().product();
        if count.checked_mul(4) != Some(e.size) {
            return Err(CheckpointError::Mismatch {
                name: name.to_owned(),
                found: format!("{} bytes for shape {:?}", e.size, e.shape),
                expected: format!("{} bytes", count.saturating_mul(4)),
            });
        }
        let bytes = &self.data[e.offset..e.offset + e.size];
        let data = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        Ok(Tensor32 {
            shape: e.shape.clone(),
            data,
        })
    }

    /// A `float32` variable that must have exactly `shape`.
    ///
    /// # Errors
    /// As [`Checkpoint::tensor`], or the shape differs.
    pub fn tensor_shaped(&self, name: &str, shape: &[usize]) -> Result<Tensor32, CheckpointError> {
        let t = self.tensor(name)?;
        if t.shape != shape {
            return Err(CheckpointError::Mismatch {
                name: name.to_owned(),
                found: format!("shaped {:?}", t.shape),
                expected: format!("shaped {shape:?}"),
            });
        }
        Ok(t)
    }
}

/// The header entry: the file must be little-endian.
fn check_header(value: &[u8]) -> Result<(), CheckpointError> {
    for (number, field) in fields(value)? {
        // BundleHeaderProto: 1 num_shards, 2 endianness (0 little, 1 big), 3 version.
        if let (2, Field::Varint(endian)) = (number, field)
            && endian != 0
        {
            return Err(CheckpointError::Unsupported("a big-endian file".to_owned()));
        }
    }
    Ok(())
}

/// One variable's entry (a `BundleEntryProto`), checked against the size of the data file.
fn entry(value: &[u8], data_len: usize) -> Result<Entry, CheckpointError> {
    let (mut dtype, mut offset, mut size) = (0u64, 0u64, 0u64);
    let mut shape = Vec::new();
    for (number, field) in fields(value)? {
        match (number, field) {
            (1, Field::Varint(v)) => dtype = v,
            (2, Field::Bytes(b)) => {
                for (n, f) in fields(b)? {
                    // TensorShapeProto: 2 dim { 1 size }.
                    if let (2, Field::Bytes(dim)) = (n, f) {
                        let mut length = 0u64;
                        for (dn, df) in fields(dim)? {
                            if let (1, Field::Varint(v)) = (dn, df) {
                                length = v;
                            }
                        }
                        shape.push(
                            usize::try_from(length).map_err(|_| bad("a dimension is too big"))?,
                        );
                    }
                }
            }
            (3, Field::Varint(shard)) if shard != 0 => {
                return Err(CheckpointError::Unsupported(
                    "more than one shard".to_owned(),
                ));
            }
            (4, Field::Varint(v)) => offset = v,
            (5, Field::Varint(v)) => size = v,
            (7, _) => {
                return Err(CheckpointError::Unsupported(
                    "a variable stored in slices".to_owned(),
                ));
            }
            _ => {}
        }
    }
    let offset = usize::try_from(offset).map_err(|_| bad("an offset is too big"))?;
    let size = usize::try_from(size).map_err(|_| bad("a size is too big"))?;
    if offset.checked_add(size).is_none_or(|end| end > data_len) {
        return Err(bad("a variable lies outside the data file"));
    }
    Ok(Entry {
        dtype,
        shape,
        offset,
        size,
    })
}

/// Walks a tar stream and hands each regular file's name (the last part of its path) and body to
/// `member`, which returns `true` when it has all it wants (the rest is not read). Bodies are
/// read only for the names `member` is interested in: the others are skipped by `want`.
fn read_tar(
    mut stream: impl Read,
    member: &mut dyn FnMut(&str, Vec<u8>) -> bool,
) -> Result<(), CheckpointError> {
    let io = |e: std::io::Error| CheckpointError::Io(e.to_string());
    let mut header = [0u8; 512];
    loop {
        if !read_full(&mut stream, &mut header).map_err(io)? {
            return Ok(()); // the archive ended without the end blocks
        }
        if header.iter().all(|&b| b == 0) {
            return Ok(());
        }
        let name = field_text(&header[0..100]);
        let size = parse_octal(&header[124..136])
            .ok_or_else(|| CheckpointError::Io("a tar entry has no readable size".to_owned()))?;
        let kind = header[156];
        let regular = kind == b'0' || kind == 0;
        let base = name.rsplit('/').next().unwrap_or("").to_owned();
        let padded = size.div_ceil(512) * 512;
        let wanted = regular && (base == INDEX_NAME || base == DATA_NAME);
        if wanted {
            if size > MAX_MEMBER {
                return Err(CheckpointError::Unsupported(format!("{base} is too big")));
            }
            let mut body = vec![0u8; size as usize];
            stream
                .read_exact(&mut body)
                .map_err(|_| CheckpointError::Io(format!("{base} is cut short")))?;
            skip(&mut stream, padded - size).map_err(io)?;
            if member(&base, body) {
                return Ok(());
            }
        } else {
            skip(&mut stream, padded).map_err(io)?;
        }
    }
}

/// Fills `buf`; `false` at the end of the stream before the first byte.
fn read_full(stream: &mut impl Read, buf: &mut [u8]) -> std::io::Result<bool> {
    let mut got = 0;
    while got < buf.len() {
        let n = stream.read(&mut buf[got..])?;
        if n == 0 {
            return if got == 0 {
                Ok(false)
            } else {
                Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "a tar header is cut short",
                ))
            };
        }
        got += n;
    }
    Ok(true)
}

fn skip(stream: &mut impl Read, mut n: u64) -> std::io::Result<()> {
    let mut sink = [0u8; 8192];
    while n > 0 {
        let take = sink.len().min(n as usize);
        let got = stream.read(&mut sink[..take])?;
        if got == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "a tar entry is cut short",
            ));
        }
        n -= got as u64;
    }
    Ok(())
}

fn field_text(field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

fn parse_octal(field: &[u8]) -> Option<u64> {
    let text = field_text(field);
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(text, 8).ok()
}
