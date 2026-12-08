//! `.vstpreset` data: the VST3 preset container other hosts store a plugin's state in.
//!
//! A 48 byte header (`VST3`, version, the class id as 32 ASCII hex digits, the offset of the
//! chunk list), the chunk data, and at the offset the list: `List`, a count, and one
//! `(id, offset, size)` entry per chunk, all little-endian. `Comp` is the component state and
//! `Cont` the controller state.

use crate::{Result, bad};

const HEADER: usize = 48;
const MAX_CHUNKS: usize = 64;

/// The component and controller states of a `.vstpreset` made for the plugin with class id
/// `class` (32 hex digits, any case). The controller state is empty when there is none.
///
/// # Errors
/// [`crate::Error::Format`] for bytes that are not a preset of that plugin.
pub fn sections(bytes: &[u8], class: &str) -> Result<(Vec<u8>, Vec<u8>)> {
    if bytes.len() < HEADER || &bytes[..4] != b"VST3" {
        return bad("not a .vstpreset");
    }
    let id = std::str::from_utf8(&bytes[8..40]).unwrap_or("");
    if !id.eq_ignore_ascii_case(class) {
        return bad("the preset is for another plugin");
    }
    let mut off = [0u8; 8];
    off.copy_from_slice(&bytes[40..48]);
    let list = usize::try_from(i64::from_le_bytes(off)).unwrap_or(usize::MAX);
    let end = list
        .checked_add(8)
        .filter(|e| *e <= bytes.len() && &bytes[list..list + 4] == b"List");
    let Some(end) = end else {
        return bad("the chunk list is missing");
    };
    let mut n = [0u8; 4];
    n.copy_from_slice(&bytes[list + 4..end]);
    let count = usize::try_from(i32::from_le_bytes(n)).unwrap_or(0);
    let (mut comp, mut cont) = (None, Vec::new());
    for i in 0..count.min(MAX_CHUNKS) {
        let at = end + i * 20;
        let Some(entry) = bytes.get(at..at + 20) else {
            return bad("the chunk list is cut short");
        };
        let mut o = [0u8; 8];
        o.copy_from_slice(&entry[4..12]);
        let mut s = [0u8; 8];
        s.copy_from_slice(&entry[12..20]);
        let (Ok(offset), Ok(size)) = (
            usize::try_from(i64::from_le_bytes(o)),
            usize::try_from(i64::from_le_bytes(s)),
        ) else {
            return bad("bad chunk bounds");
        };
        let Some(data) = offset.checked_add(size).and_then(|e| bytes.get(offset..e)) else {
            return bad("a chunk lies outside the preset");
        };
        match &entry[..4] {
            b"Comp" => comp = Some(data.to_vec()),
            b"Cont" => cont = data.to_vec(),
            _ => {}
        }
    }
    match comp {
        Some(c) => Ok((c, cont)),
        None => bad("the preset has no component state"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLASS: &str = "56534558667350736572756D20320000";

    fn preset(comp: &[u8], cont: &[u8]) -> Vec<u8> {
        let mut out = b"VST3".to_vec();
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(CLASS.as_bytes());
        let list = (HEADER + comp.len() + cont.len()) as i64;
        out.extend_from_slice(&list.to_le_bytes());
        out.extend_from_slice(comp);
        out.extend_from_slice(cont);
        out.extend_from_slice(b"List");
        out.extend_from_slice(&2i32.to_le_bytes());
        for (id, at, len) in [
            (b"Comp", HEADER, comp.len()),
            (b"Cont", HEADER + comp.len(), cont.len()),
        ] {
            out.extend_from_slice(id);
            out.extend_from_slice(&(at as i64).to_le_bytes());
            out.extend_from_slice(&(len as i64).to_le_bytes());
        }
        out
    }

    #[test]
    fn both_sections_come_out() {
        let p = preset(b"component", b"controller");
        let (a, b) = sections(&p, &CLASS.to_ascii_lowercase()).unwrap();
        assert_eq!(
            (a.as_slice(), b.as_slice()),
            (&b"component"[..], &b"controller"[..])
        );
    }

    #[test]
    fn another_plugin_or_damaged_bytes_are_refused() {
        let p = preset(b"component", b"");
        assert!(sections(&p, "00000000000000000000000000000000").is_err());
        assert!(sections(&p[..60], CLASS).is_err());
        assert!(sections(b"VST3", CLASS).is_err());
    }
}
