//! The wire bounds of an ARA document in a child process, and the helpers that keep them.
//!
//! The ARA messages travel on slot 0 of a group child (see [`crate::group`]). Every one of them is
//! bounded, and an oversized message is refused **before** anything is allocated for it:
//!
//! * the JSON of a message is read with [`MAX_ARA_JSON`] as its limit (the length comes first on
//!   the wire), and a blob with the limit of its message kind, [`MAX_ARA_PART`] at most;
//! * the edits of one message are at most [`MAX_ARA_OPS`], every name and persistent id at most
//!   [`MAX_ARA_TEXT`] bytes, every path [`MAX_ARA_PATH`] bytes ([`check_ops`]);
//! * a document archive is at most [`MAX_ARA_ARCHIVE`] bytes and travels as a sequence of parts of
//!   at most [`MAX_ARA_PART`] bytes: the header of the message names the total and the number of
//!   parts, [`BlobAssembler`] checks both before it takes the first byte and every part against
//!   what is still expected.
//!
//! The sender checks the same bounds, so a caller learns of an oversized request from the
//! function that sends it, not from a broken channel.

use atomik_plugin_ara::{AraError, GraphError, GraphOp};
use serde::{Deserialize, Serialize};

/// The most edits one message carries; a larger plan is split across edit cycles by its caller.
pub const MAX_ARA_OPS: usize = 65_536;
/// The longest name, persistent id or other text of an edit, in bytes.
pub const MAX_ARA_TEXT: usize = 1024;
/// The longest path, in bytes.
pub const MAX_ARA_PATH: usize = 32 * 1024;
/// The most folders a document may read its sources from.
pub const MAX_ARA_FOLDERS: usize = 64;
/// The most points one tempo or meter map of the musical context carries.
pub const MAX_ARA_POINTS: usize = 1 << 20;
/// The most bytes of a document archive.
pub const MAX_ARA_ARCHIVE: usize = 256 << 20;
/// The most bytes of one part of an archive (a part is one frame blob, under the 64 MiB frame).
pub const MAX_ARA_PART: usize = 32 << 20;
/// The most bytes of the JSON of one ARA message.
pub const MAX_ARA_JSON: usize = 16 << 20;

/// How an ARA call failed, on the wire: the kind of [`AraError`] it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireAraErrorKind {
    /// [`AraError::Refused`].
    Refused,
    /// [`AraError::Graph`]: `at` is the index of the edit.
    Graph,
    /// [`AraError::Plugin`].
    Plugin,
    /// [`AraError::Failed`].
    Failed,
    /// [`AraError::InstancesAlive`]: the text is the count.
    InstancesAlive,
    /// [`AraError::Invalid`].
    Invalid,
    /// [`AraError::Unsupported`]: the text names what the plug-in lacks.
    Unsupported,
    /// [`AraError::ArchiveId`].
    ArchiveId,
}

/// An [`AraError`] as `(kind, index of the failed edit, text)`.
pub fn wire_ara_error(e: &AraError) -> (WireAraErrorKind, Option<u64>, String) {
    match e {
        AraError::Refused(t) => (WireAraErrorKind::Refused, None, t.clone()),
        AraError::Graph(g) => (
            WireAraErrorKind::Graph,
            Some(g.index as u64),
            g.text.clone(),
        ),
        AraError::Plugin(t) => (WireAraErrorKind::Plugin, None, t.clone()),
        AraError::Failed(t) => (WireAraErrorKind::Failed, None, t.clone()),
        AraError::InstancesAlive(n) => (WireAraErrorKind::InstancesAlive, None, n.to_string()),
        AraError::Invalid(t) => (WireAraErrorKind::Invalid, None, t.clone()),
        AraError::Unsupported(t) => (WireAraErrorKind::Unsupported, None, (*t).to_string()),
        AraError::ArchiveId(t) => (WireAraErrorKind::ArchiveId, None, t.clone()),
        AraError::Lost(t) => (WireAraErrorKind::Failed, None, t.clone()),
    }
}

/// The [`AraError`] a wire failure stands for.
pub fn ara_error_of(kind: WireAraErrorKind, at: Option<u64>, text: String) -> AraError {
    match kind {
        WireAraErrorKind::Refused => AraError::Refused(text),
        WireAraErrorKind::Graph => AraError::Graph(GraphError {
            index: usize::try_from(at.unwrap_or(0)).unwrap_or(0),
            text,
        }),
        WireAraErrorKind::Plugin => AraError::Plugin(text),
        WireAraErrorKind::Failed => AraError::Failed(text),
        WireAraErrorKind::InstancesAlive => AraError::InstancesAlive(text.parse().unwrap_or(0)),
        WireAraErrorKind::Invalid => AraError::Invalid(text),
        WireAraErrorKind::Unsupported => {
            AraError::Plugin(format!("the ARA plug-in does not implement {text}"))
        }
        WireAraErrorKind::ArchiveId => AraError::ArchiveId(text),
    }
}

fn too_long(what: &str, len: usize, limit: usize) -> String {
    format!("{what} is {len} bytes, over the limit of {limit}")
}

/// Checks a text against [`MAX_ARA_TEXT`].
///
/// # Errors
/// The text says which bound the text is over.
pub fn check_text(what: &str, text: &str) -> Result<(), String> {
    if text.len() > MAX_ARA_TEXT {
        return Err(too_long(what, text.len(), MAX_ARA_TEXT));
    }
    Ok(())
}

/// Checks a path against [`MAX_ARA_PATH`].
///
/// # Errors
/// The text says which bound the path is over.
pub fn check_path(what: &str, path: &str) -> Result<(), String> {
    if path.len() > MAX_ARA_PATH {
        return Err(too_long(what, path.len(), MAX_ARA_PATH));
    }
    Ok(())
}

/// Checks a list of edits against the bounds of one message: the count, every text and path, and
/// the length of the tempo and meter maps. The same check runs where the message is sent and
/// where it is read.
///
/// # Errors
/// The text names the first bound that is exceeded.
pub fn check_ops(ops: &[GraphOp]) -> Result<(), String> {
    if ops.len() > MAX_ARA_OPS {
        return Err(format!(
            "{} edits in one message, over the limit of {MAX_ARA_OPS}",
            ops.len()
        ));
    }
    for op in ops {
        match op {
            GraphOp::SetDocument { name } => check_text("a document name", name)?,
            GraphOp::PutContext { spec } => {
                check_text("a context name", &spec.name)?;
                if spec.tempo.len() > MAX_ARA_POINTS || spec.bars.len() > MAX_ARA_POINTS {
                    return Err(format!(
                        "a tempo or meter map of more than {MAX_ARA_POINTS} points"
                    ));
                }
            }
            GraphOp::PutSequence { spec, .. } => check_text("a sequence name", &spec.name)?,
            GraphOp::PutSource { spec, .. } => {
                check_text("a source name", &spec.name)?;
                check_text("a source id", &spec.persistent)?;
                check_path("a source path", &spec.path.to_string_lossy())?;
            }
            GraphOp::PutModification { spec, .. } | GraphOp::CloneModification { spec, .. } => {
                check_text("a modification name", &spec.name)?;
                check_text("a modification id", &spec.persistent)?;
            }
            GraphOp::PutRegion { spec, .. } => check_text("a region name", &spec.name)?,
            GraphOp::DropContext
            | GraphOp::DropSequence { .. }
            | GraphOp::SourceContentChanged { .. }
            | GraphOp::DropSource { .. }
            | GraphOp::DropModification { .. }
            | GraphOp::DropRegion { .. } => {}
        }
    }
    Ok(())
}

/// How many parts a blob of `bytes` bytes travels in: at least one (an empty blob is one empty
/// part), then one per [`MAX_ARA_PART`].
pub fn part_count(bytes: usize) -> u32 {
    u32::try_from(bytes.div_ceil(MAX_ARA_PART).max(1)).unwrap_or(u32::MAX)
}

/// The parts of a blob, in order: at least one, each at most [`MAX_ARA_PART`] bytes.
pub fn parts_of(blob: &[u8]) -> impl Iterator<Item = &[u8]> {
    let empty = blob.is_empty();
    blob.chunks(MAX_ARA_PART).chain(empty.then_some(&[][..]))
}

/// Puts the parts of an archive back together, refusing what is over a bound before it takes
/// the bytes.
#[derive(Debug)]
pub struct BlobAssembler {
    bytes: usize,
    parts: u32,
    next: u32,
    data: Vec<u8>,
}

impl BlobAssembler {
    /// Begins an archive of `bytes` bytes in `parts` parts.
    ///
    /// # Errors
    /// The total is over [`MAX_ARA_ARCHIVE`], or the number of parts is not the one a blob of that
    /// size travels in. Nothing is allocated.
    pub fn new(bytes: u64, parts: u32) -> Result<Self, String> {
        let bytes = usize::try_from(bytes).unwrap_or(usize::MAX);
        if bytes > MAX_ARA_ARCHIVE {
            return Err(format!(
                "an archive of {bytes} bytes is over the limit of {MAX_ARA_ARCHIVE}"
            ));
        }
        if parts != part_count(bytes) {
            return Err(format!(
                "an archive of {bytes} bytes comes in {} parts, not {parts}",
                part_count(bytes)
            ));
        }
        Ok(Self {
            bytes,
            parts,
            next: 0,
            data: Vec::new(),
        })
    }

    /// Takes the next part (`index` counts from 0 and must follow the one before).
    ///
    /// # Errors
    /// The part is out of order, over [`MAX_ARA_PART`], or more than the archive still expects.
    /// Nothing is taken then.
    pub fn push(&mut self, index: u32, part: &[u8]) -> Result<(), String> {
        if index != self.next || index >= self.parts {
            return Err(format!(
                "archive part {index} came when part {} was due",
                self.next
            ));
        }
        if part.len() > MAX_ARA_PART {
            return Err(too_long("an archive part", part.len(), MAX_ARA_PART));
        }
        if part.len() > self.bytes - self.data.len() {
            return Err("an archive part is longer than the archive says it is".to_string());
        }
        self.data.extend_from_slice(part);
        self.next += 1;
        Ok(())
    }

    /// True once every part came and the sizes agree.
    pub fn is_complete(&self) -> bool {
        self.next == self.parts && self.data.len() == self.bytes
    }

    /// The archive, once complete.
    ///
    /// # Errors
    /// Parts are still missing, or they add up to less than the header said.
    pub fn finish(self) -> Result<Vec<u8>, String> {
        if self.is_complete() {
            Ok(self.data)
        } else {
            Err(format!(
                "the archive is incomplete: {} of {} bytes in {} of {} parts",
                self.data.len(),
                self.bytes,
                self.next,
                self.parts
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_plugin_ara::{ContextSpec, ModificationId, SourceId, SourceSpec, TempoPoint};
    use std::path::PathBuf;

    fn source(name: &str, path: &str) -> GraphOp {
        GraphOp::PutSource {
            id: SourceId(1),
            spec: SourceSpec {
                persistent: "s1".into(),
                name: name.into(),
                path: PathBuf::from(path),
                frames: 10,
                rate: 48_000,
                channels: 2,
                dormant: false,
            },
        }
    }

    #[test]
    fn the_bounds_are_the_documented_ones() {
        assert_eq!(MAX_ARA_OPS, 65_536);
        assert_eq!(MAX_ARA_TEXT, 1024);
        assert_eq!(MAX_ARA_PATH, 32 * 1024);
        assert_eq!(MAX_ARA_ARCHIVE, 256 << 20);
        const {
            assert!(MAX_ARA_PART <= 64 << 20, "a part is at most 64 MiB");
            assert!(
                MAX_ARA_PART + MAX_ARA_JSON < crate::group::MAX_SLOT_PAYLOAD,
                "a part and the JSON of its message fit one slot frame"
            );
        }
    }

    #[test]
    fn an_edit_list_over_a_bound_is_refused() {
        assert!(check_ops(&[source("ok", "a.wav")]).is_ok());
        let long = "x".repeat(MAX_ARA_TEXT + 1);
        assert!(check_ops(&[source(&long, "a.wav")]).is_err());
        let path = "p".repeat(MAX_ARA_PATH + 1);
        assert!(check_ops(&[source("ok", &path)]).is_err());
        let many = vec![GraphOp::DropContext; MAX_ARA_OPS + 1];
        assert!(check_ops(&many).is_err());
        assert!(check_ops(&many[..MAX_ARA_OPS]).is_ok());
        let ctx = GraphOp::PutContext {
            spec: ContextSpec {
                name: "c".into(),
                tempo: vec![
                    TempoPoint {
                        frame: 0,
                        quarter: 0.0
                    };
                    MAX_ARA_POINTS + 1
                ],
                bars: Vec::new(),
            },
        };
        assert!(check_ops(&[ctx]).is_err());
        assert!(
            check_ops(&[GraphOp::DropModification {
                id: ModificationId(1),
                keep_for_undo: false
            }])
            .is_ok()
        );
    }

    #[test]
    fn a_blob_is_cut_into_parts_and_put_back_together() {
        assert_eq!(part_count(0), 1);
        assert_eq!(part_count(1), 1);
        assert_eq!(part_count(MAX_ARA_PART), 1);
        assert_eq!(part_count(MAX_ARA_PART + 1), 2);
        assert_eq!(part_count(MAX_ARA_ARCHIVE), 8);
        let blob: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        assert_eq!(parts_of(&blob).count(), 1);
        assert_eq!(parts_of(&[]).count(), 1, "an empty blob is one empty part");
        let mut a = BlobAssembler::new(blob.len() as u64, 1).unwrap();
        a.push(0, &blob).unwrap();
        assert_eq!(a.finish().unwrap(), blob);
        let a = BlobAssembler::new(0, 1).unwrap();
        assert!(!a.is_complete(), "no part came yet");
    }

    #[test]
    fn an_archive_header_over_a_bound_is_refused_before_a_byte_is_taken() {
        assert!(BlobAssembler::new(MAX_ARA_ARCHIVE as u64 + 1, 9).is_err());
        assert!(BlobAssembler::new(u64::MAX, u32::MAX).is_err());
        assert!(
            BlobAssembler::new(100, 2).is_err(),
            "100 bytes are one part"
        );
        assert!(BlobAssembler::new(MAX_ARA_ARCHIVE as u64, 7).is_err());
        let a = BlobAssembler::new(MAX_ARA_ARCHIVE as u64, 8).unwrap();
        assert_eq!(a.data.capacity(), 0, "nothing was allocated for the header");
    }

    #[test]
    fn parts_out_of_order_over_a_bound_or_lying_about_the_total_are_refused() {
        let mut a = BlobAssembler::new(MAX_ARA_PART as u64 + 10, 2).unwrap();
        assert!(a.push(1, &[0; 10]).is_err(), "part 1 before part 0");
        assert!(
            a.push(0, &vec![0; MAX_ARA_PART + 1]).is_err(),
            "a part over the bound"
        );
        a.push(0, &vec![0; MAX_ARA_PART]).unwrap();
        assert!(a.push(1, &[0; 11]).is_err(), "more than the header said");
        assert!(a.push(0, &[]).is_err(), "part 0 again");
        a.push(1, &[0; 10]).unwrap();
        assert!(a.push(2, &[]).is_err(), "a part past the last");
        assert_eq!(a.finish().unwrap().len(), MAX_ARA_PART + 10);
        // A last part that is short of what the header said is an incomplete archive.
        let mut short = BlobAssembler::new(20, 1).unwrap();
        short.push(0, &[0; 5]).unwrap();
        assert!(short.finish().is_err());
    }

    #[test]
    fn an_error_survives_the_wire() {
        for e in [
            AraError::Refused("r".into()),
            AraError::Graph(GraphError {
                index: 7,
                text: "g".into(),
            }),
            AraError::Plugin("p".into()),
            AraError::Failed("f".into()),
            AraError::InstancesAlive(3),
            AraError::Invalid("i".into()),
            AraError::ArchiveId("a".into()),
        ] {
            let (kind, at, text) = wire_ara_error(&e);
            assert_eq!(ara_error_of(kind, at, text), e);
        }
        let (kind, at, text) = wire_ara_error(&AraError::Unsupported("restoreObjectsFromArchive"));
        assert!(
            ara_error_of(kind, at, text)
                .to_string()
                .contains("restoreObjectsFromArchive")
        );
    }
}
