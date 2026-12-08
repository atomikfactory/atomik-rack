//! EA IFF-85 chunks as Reason writes them: `FORM`, `CAT ` and `LIST` containers with a type,
//! leaf chunks with a tag, big-endian u32 sizes, padded to an even size.

use crate::x15::be32;
use crate::{Result, bad};

/// The most nesting levels followed.
pub const MAX_DEPTH: usize = 64;

/// One chunk of a byte buffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// The tag (`FORM`, `CAT `, `LIST` or a leaf tag).
    pub tag: [u8; 4],
    /// The container type, for containers.
    pub kind: Option<[u8; 4]>,
    /// First byte of the payload (after the type, for containers).
    pub start: usize,
    /// End of the payload.
    pub end: usize,
}

impl Chunk {
    /// True for a container of type `kind`.
    pub fn is(&self, kind: &[u8; 4]) -> bool {
        self.kind.as_ref() == Some(kind)
    }

    /// The payload in `data`.
    pub fn payload<'a>(&self, data: &'a [u8]) -> &'a [u8] {
        &data[self.start..self.end]
    }
}

fn is_container(tag: &[u8]) -> bool {
    tag == b"FORM" || tag == b"CAT " || tag == b"LIST"
}

/// The chunks of `data[start..end]`, in order.
///
/// # Errors
/// [`crate::Error::Format`] for a chunk that runs past `end`.
pub fn children(data: &[u8], start: usize, end: usize) -> Result<Vec<Chunk>> {
    if end > data.len() || start > end {
        return bad("chunk range outside the data");
    }
    let mut out = Vec::new();
    let mut o = start;
    while o + 8 <= end {
        let tag: [u8; 4] = [data[o], data[o + 1], data[o + 2], data[o + 3]];
        let size = be32(&data[o + 4..o + 8]) as usize;
        let payload_end = (o + 8)
            .checked_add(size)
            .filter(|&e| e <= end)
            .ok_or_else(|| {
                crate::Error::Format(format!(
                    "chunk {} at {o} ({size} bytes) runs past its container",
                    String::from_utf8_lossy(&tag)
                ))
            })?;
        if is_container(&tag) {
            if size < 4 {
                return bad(format!("container at {o} has no type"));
            }
            let kind = [data[o + 8], data[o + 9], data[o + 10], data[o + 11]];
            out.push(Chunk {
                tag,
                kind: Some(kind),
                start: o + 12,
                end: payload_end,
            });
        } else {
            out.push(Chunk {
                tag,
                kind: None,
                start: o + 8,
                end: payload_end,
            });
        }
        o = payload_end + (size & 1);
    }
    Ok(out)
}

/// The children of a container chunk.
///
/// # Errors
/// As [`children`].
pub fn kids(data: &[u8], c: &Chunk) -> Result<Vec<Chunk>> {
    children(data, c.start, c.end)
}

/// The first chunk of `list` with leaf tag `tag`.
pub fn leaf<'a>(list: &'a [Chunk], tag: &[u8; 4]) -> Option<&'a Chunk> {
    list.iter().find(|c| c.kind.is_none() && &c.tag == tag)
}

/// The first container of `list` of type `kind`.
pub fn container<'a>(list: &'a [Chunk], kind: &[u8; 4]) -> Option<&'a Chunk> {
    list.iter().find(|c| c.is(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_nested_chunks_and_pads() {
        // FORM TEST { ABCD [3] "xyz" + pad }
        let mut d = b"FORM\x00\x00\x00\x10TESTABCD\x00\x00\x00\x03xyz\x00".to_vec();
        d.extend_from_slice(b"LEAF\x00\x00\x00\x00");
        let top = children(&d, 0, d.len()).unwrap();
        assert_eq!(top.len(), 2);
        assert!(top[0].is(b"TEST"));
        let inner = kids(&d, &top[0]).unwrap();
        assert_eq!(inner[0].payload(&d), b"xyz");
        assert_eq!(&top[1].tag, b"LEAF");
    }

    #[test]
    fn a_chunk_past_its_container_is_an_error() {
        let d = b"ABCD\x00\x00\x00\x10xy".to_vec();
        assert!(children(&d, 0, d.len()).is_err());
    }
}
