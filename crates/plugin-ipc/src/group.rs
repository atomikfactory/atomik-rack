//! The wire of a plugin group: one child process that hosts several plugin instances.
//!
//! A group child reads and writes **slot frames** on its stdin and stdout instead of plain
//! control frames:
//!
//! ```text
//! u32 little endian   the slot (0 is the group itself, 1 and up are the instances)
//! u32 little endian   length of the inner frame, in bytes
//! inner frame         one complete control frame (see the frame module), exactly as an
//!                     ungrouped child reads or writes it
//! ```
//!
//! Every instance of the group talks to its own `Link` through its slot, so a slot carries the
//! same Hello, the same requests and the same answers an ungrouped child does. Slot 0 carries the
//! few group messages ([`ToGroup`], [`FromGroup`]). An ungrouped child never sees a slot frame:
//! with the default setting nothing on the wire changes.

use crate::ara::{MAX_ARA_JSON, MAX_ARA_PART, WireAraErrorKind};
use crate::frame::{read_frame_with, write_frame_with};
use crate::layout::{MAX_FRAME_BYTES, MAX_REPLY_JSON_BYTES};
use atomik_plugin_ara::{AraEvent, GraphOp};
use atomik_plugin_host::AraInfo;
use serde::{Deserialize, Serialize};
use std::io::{self, Cursor, Read, Write};

/// The slot of the group itself.
pub const GROUP_SLOT: u32 = 0;

/// Most instances one group child hosts; the next one starts another child.
pub const MAX_GROUP_INSTANCES: usize = 16;

/// The longest inner frame a slot frame may carry: a control frame whose JSON and blob are both
/// at their largest.
pub const MAX_SLOT_PAYLOAD: usize = MAX_FRAME_BYTES + MAX_REPLY_JSON_BYTES + 16;

/// The ARA roles an instance of an ARA group child is bound with: the roles the document's design
/// gives to some instance (`known`) and the ones of this instance (`assigned`), as the bits of
/// `atomik_plugin_host::AraRoles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRoles {
    /// Every role some instance of the document has.
    pub known: u32,
    /// The roles of this instance.
    pub assigned: u32,
}

/// Parent to child, on slot 0.
///
/// The ARA messages (every variant that starts with `Ara`) belong to a child that holds an ARA
/// document: [`ToGroup::AraOpen`] is the first message such a child gets, and a child that began
/// as an ordinary group refuses it. Every request carries an `id` and is answered by exactly one
/// of [`FromGroup::AraOpened`], [`FromGroup::AraOk`], [`FromGroup::AraApplied`],
/// [`FromGroup::AraArchive`], [`FromGroup::AraPreserving`] or [`FromGroup::AraErr`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum ToGroup {
    /// Adds an instance to the group: its slot, the plugin it hosts and the shared block and
    /// doorbell the parent made for it. The instance then greets on its own slot like an
    /// ungrouped child does.
    Attach {
        /// The slot of the instance (1 and up).
        slot: u32,
        /// The plugin file (ignored by the built-in test plugins).
        plugin_file: String,
        /// The plugin's id inside the file.
        plugin_id: String,
        /// The shared block file of the instance.
        block: String,
        /// The doorbell name of the instance.
        doorbell: String,
        /// The instance is bound to the child's ARA document with these roles, right after it
        /// is created. An ordinary group child refuses it, and an ARA child refuses an instance
        /// without it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ara: Option<WireRoles>,
    },
    /// Opens the plugin's ARA document: loads its library, initialises ARA and makes the document
    /// controller. The first message of an ARA child; one per child.
    AraOpen {
        /// Request id.
        id: u64,
        /// The plugin file.
        plugin_file: String,
        /// The plugin's id inside the file.
        plugin_id: String,
        /// The document's name.
        name: String,
        /// The sample rate of the song and of every source, in hertz.
        rate: u32,
        /// The folders the sources may be read from: a path outside them is refused.
        folders: Vec<String>,
    },
    /// One edit cycle.
    AraApply {
        /// Request id.
        id: u64,
        /// The edits.
        ops: Vec<GraphOp>,
    },
    /// Lets the plugin read the samples of a source, or stops it.
    AraSetAccess {
        /// Request id.
        id: u64,
        /// The source.
        source: u64,
        /// On or off.
        on: bool,
    },
    /// Stores the whole document; the answer is [`FromGroup::AraArchive`].
    AraStore {
        /// Request id.
        id: u64,
    },
    /// Makes the graph and restores the plugin from an archive in one edit cycle. The first part
    /// of the archive follows the frame as its blob, the others come as [`ToGroup::AraBlobPart`]
    /// frames of the same `id`; the request is carried out when they have all come.
    AraRestore {
        /// Request id.
        id: u64,
        /// The edits that make the graph.
        ops: Vec<GraphOp>,
        /// The archive id the archive was stored under.
        archive_id: String,
        /// The archive's size, in bytes.
        bytes: u64,
        /// How many parts it comes in.
        parts: u32,
    },
    /// A part of an archive after the first, for [`ToGroup::AraRestore`]; the blob is the part.
    AraBlobPart {
        /// The id of the restore it belongs to.
        id: u64,
        /// The part's number, counting from 1.
        index: u32,
    },
    /// Asks whether a modification preserves its source's signal.
    AraPreserving {
        /// Request id.
        id: u64,
        /// The modification.
        modification: u64,
    },
    /// Asks the plugin to analyse a source.
    AraRequestAnalysis {
        /// Request id.
        id: u64,
        /// The source.
        source: u64,
    },
    /// Ends the document: access off, the graph and the plugin's controller destroyed.
    AraClose {
        /// Request id.
        id: u64,
    },
}

/// Child to parent, on slot 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum FromGroup {
    /// The instance could not be added (the block or the doorbell would not open, no audio
    /// thread). The slot is closed.
    AttachFailed {
        /// The slot.
        slot: u32,
        /// Why.
        text: String,
    },
    /// The instance left the group (it was asked to end, or its channel broke). The slot is
    /// closed.
    Detached {
        /// The slot.
        slot: u32,
    },
    /// The document is open.
    AraOpened {
        /// Request id.
        id: u64,
        /// What the plugin's factory says of itself.
        info: AraInfo,
        /// The API generation agreed with the plugin.
        generation: u32,
    },
    /// The request is done.
    AraOk {
        /// Request id.
        id: u64,
    },
    /// An edit cycle (or a restore) is done.
    AraApplied {
        /// Request id.
        id: u64,
        /// The sources whose sample access it switched off and that live on.
        access_off: Vec<u64>,
    },
    /// The document's archive: the first part follows the frame as its blob, the others come as
    /// [`FromGroup::AraBlobPart`] frames of the same `id` right after it.
    AraArchive {
        /// Request id.
        id: u64,
        /// The archive's size, in bytes.
        bytes: u64,
        /// How many parts it comes in.
        parts: u32,
    },
    /// A part of an archive after the first; the blob is the part.
    AraBlobPart {
        /// The id of the store it belongs to.
        id: u64,
        /// The part's number, counting from 1.
        index: u32,
    },
    /// Whether a modification preserves the signal; none when the plugin cannot say.
    AraPreserving {
        /// Request id.
        id: u64,
        /// The answer.
        value: Option<bool>,
    },
    /// The request failed.
    AraErr {
        /// Request id.
        id: u64,
        /// What kind of failure.
        kind: WireAraErrorKind,
        /// The index of the edit that failed, for an edit the interface refused.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<u64>,
        /// The plugin's or the host's words.
        text: String,
    },
    /// Something happened in the plugin: a change, progress, a transport request. Sent before the
    /// answer of the request that caused it.
    AraNote {
        /// What happened.
        event: AraEvent,
    },
}

impl ToGroup {
    /// The longest blob this message may carry (0: none), which a reader checks before it
    /// takes the blob off the stream.
    pub fn blob_limit(&self) -> usize {
        match self {
            ToGroup::AraRestore { .. } | ToGroup::AraBlobPart { .. } => MAX_ARA_PART,
            _ => 0,
        }
    }
}

impl FromGroup {
    /// The longest blob this message may carry (0: none).
    pub fn blob_limit(&self) -> usize {
        match self {
            FromGroup::AraArchive { .. } | FromGroup::AraBlobPart { .. } => MAX_ARA_PART,
            _ => 0,
        }
    }
}

/// Reads the inner frame of a slot-0 message to a group child. The JSON is held to
/// [`MAX_ARA_JSON`] and the blob to what the message kind may carry, both before they are
/// allocated.
///
/// # Errors
/// `InvalidData` for a frame over a bound or one that is not a [`ToGroup`].
pub fn read_to_group(inner: Vec<u8>) -> io::Result<(ToGroup, Option<Vec<u8>>)> {
    read_frame_with(&mut Cursor::new(inner), MAX_ARA_JSON, ToGroup::blob_limit)
}

/// Reads the inner frame of a slot-0 message from a group child: the JSON is held to
/// [`MAX_REPLY_JSON_BYTES`] and the blob to what the message kind may carry.
///
/// # Errors
/// `InvalidData` for a frame over a bound or one that is not a [`FromGroup`].
pub fn read_from_group(inner: Vec<u8>) -> io::Result<(FromGroup, Option<Vec<u8>>)> {
    read_frame_with(
        &mut Cursor::new(inner),
        MAX_REPLY_JSON_BYTES,
        FromGroup::blob_limit,
    )
}

/// The whole slot-0 frame of a message to a group child, ready to write: refused here when the
/// JSON or the blob is over a bound, so the caller knows before anything is sent.
///
/// # Errors
/// `InvalidData` for a message or blob over a bound.
pub fn to_group_frame(msg: &ToGroup, blob: Option<&[u8]>) -> io::Result<Vec<u8>> {
    group_frame(msg, blob, msg.blob_limit(), MAX_ARA_JSON)
}

/// The whole slot-0 frame of a message from a group child: see [`to_group_frame`], with the
/// bound of the replies' JSON.
///
/// # Errors
/// `InvalidData` for a message or blob over a bound.
pub fn from_group_frame(msg: &FromGroup, blob: Option<&[u8]>) -> io::Result<Vec<u8>> {
    group_frame(msg, blob, msg.blob_limit(), MAX_REPLY_JSON_BYTES)
}

fn group_frame(
    msg: &impl Serialize,
    blob: Option<&[u8]>,
    blob_limit: usize,
    json_limit: usize,
) -> io::Result<Vec<u8>> {
    if blob.is_some_and(|b| b.len() > blob_limit) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "a blob over what the message may carry",
        ));
    }
    let mut inner = Vec::new();
    write_frame_with(&mut inner, msg, blob, json_limit)?;
    let mut outer = Vec::new();
    write_slot_frame(&mut outer, GROUP_SLOT, &inner)?;
    Ok(outer)
}

/// Writes one slot frame. Flushes `w`.
///
/// # Errors
/// `InvalidData` for an inner frame over [`MAX_SLOT_PAYLOAD`]; the writer's own errors.
pub fn write_slot_frame(w: &mut impl Write, slot: u32, inner: &[u8]) -> io::Result<()> {
    if inner.len() > MAX_SLOT_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "a slot frame of {} bytes is over the limit of {MAX_SLOT_PAYLOAD}",
                inner.len()
            ),
        ));
    }
    let mut out = Vec::with_capacity(8 + inner.len());
    out.extend_from_slice(&slot.to_le_bytes());
    out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    out.extend_from_slice(inner);
    w.write_all(&out)?;
    w.flush()
}

/// Reads one slot frame: the slot and the inner frame's bytes. A stream that ends inside the
/// frame or before it is `UnexpectedEof`; an inner frame over [`MAX_SLOT_PAYLOAD`] is
/// `InvalidData`. The buffer grows as bytes arrive, so a lying length cannot make the reader
/// allocate the whole limit for a stream that ends early.
///
/// # Errors
/// As above.
pub fn read_slot_frame(r: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0u8; 8];
    r.read_exact(&mut head)?;
    let slot = u32::from_le_bytes([head[0], head[1], head[2], head[3]]);
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    if len > MAX_SLOT_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a slot frame of {len} bytes is over the limit of {MAX_SLOT_PAYLOAD}"),
        ));
    }
    let mut inner = Vec::new();
    Read::take(&mut *r, len as u64).read_to_end(&mut inner)?;
    if inner.len() != len {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "the stream ended inside a slot frame",
        ));
    }
    Ok((slot, inner))
}

/// A writer that gathers what one frame writes and sends it as a slot frame on `flush`, so the
/// several `write_all` calls of a frame (its length and JSON, then its blob) leave as one.
#[derive(Debug)]
pub struct SlotWriter<W: Write> {
    slot: u32,
    out: W,
    pending: Vec<u8>,
}

impl<W: Write> SlotWriter<W> {
    /// A writer for `slot` that sends its frames to `out`.
    pub fn new(slot: u32, out: W) -> Self {
        Self {
            slot,
            out,
            pending: Vec::new(),
        }
    }
}

impl<W: Write> Write for SlotWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let inner = std::mem::take(&mut self.pending);
        write_slot_frame(&mut self.out, self.slot, &inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{read_frame, write_frame};
    use crate::message::ToChild;
    use std::io::Cursor;

    #[test]
    fn a_slot_frame_round_trips_with_its_slot_and_its_bytes() {
        let mut wire = Vec::new();
        write_slot_frame(&mut wire, 7, b"hello").unwrap();
        write_slot_frame(&mut wire, 0, b"").unwrap();
        let mut r = Cursor::new(wire);
        assert_eq!(read_slot_frame(&mut r).unwrap(), (7, b"hello".to_vec()));
        assert_eq!(read_slot_frame(&mut r).unwrap(), (0, Vec::new()));
        assert_eq!(
            read_slot_frame(&mut r).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn a_control_frame_with_a_blob_survives_the_slot_envelope() {
        let mut inner = Vec::new();
        write_frame(&mut inner, &ToChild::RestoreState { id: 4 }, Some(b"state")).unwrap();
        let mut wire = Vec::new();
        write_slot_frame(&mut wire, 3, &inner).unwrap();
        let (slot, bytes) = read_slot_frame(&mut Cursor::new(wire)).unwrap();
        assert_eq!(slot, 3);
        let (msg, blob) = read_frame::<ToChild>(&mut Cursor::new(bytes)).unwrap();
        assert_eq!(msg, ToChild::RestoreState { id: 4 });
        assert_eq!(blob.as_deref(), Some(&b"state"[..]));
    }

    #[test]
    fn a_slot_writer_sends_one_slot_frame_per_flush_whatever_the_write_calls() {
        let mut wire = Vec::new();
        {
            let mut w = SlotWriter::new(2, &mut wire);
            write_frame(&mut w, &ToChild::Shutdown, None).unwrap();
            write_frame(&mut w, &ToChild::Flush { id: 9 }, Some(b"xy")).unwrap();
        }
        let mut r = Cursor::new(wire);
        let (s1, a) = read_slot_frame(&mut r).unwrap();
        let (s2, b) = read_slot_frame(&mut r).unwrap();
        assert_eq!((s1, s2), (2, 2));
        assert_eq!(
            read_frame::<ToChild>(&mut Cursor::new(a)).unwrap().0,
            ToChild::Shutdown
        );
        let (msg, blob) = read_frame::<ToChild>(&mut Cursor::new(b)).unwrap();
        assert_eq!(msg, ToChild::Flush { id: 9 });
        assert_eq!(blob.as_deref(), Some(&b"xy"[..]));
        assert!(read_slot_frame(&mut r).is_err(), "nothing else was written");
    }

    #[test]
    fn a_frame_over_the_limit_is_refused_before_it_is_read_or_written() {
        let mut wire = Vec::new();
        wire.extend_from_slice(&1u32.to_le_bytes());
        wire.extend_from_slice(&((MAX_SLOT_PAYLOAD + 1) as u32).to_le_bytes());
        assert_eq!(
            read_slot_frame(&mut Cursor::new(wire)).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        let big = vec![0u8; MAX_SLOT_PAYLOAD + 1];
        assert_eq!(
            write_slot_frame(&mut Vec::new(), 1, &big)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn a_stream_that_ends_inside_a_frame_is_an_unexpected_eof() {
        let mut wire = Vec::new();
        write_slot_frame(&mut wire, 1, b"abcdef").unwrap();
        wire.truncate(wire.len() - 2);
        assert_eq!(
            read_slot_frame(&mut Cursor::new(wire)).unwrap_err().kind(),
            io::ErrorKind::UnexpectedEof
        );
    }

    #[test]
    fn the_group_messages_round_trip() {
        let attach = ToGroup::Attach {
            slot: 2,
            plugin_file: "a.clap".to_string(),
            plugin_id: "x.y".to_string(),
            block: "b".to_string(),
            doorbell: "d".to_string(),
            ara: None,
        };
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &attach, None).unwrap();
        assert_eq!(
            read_frame::<ToGroup>(&mut Cursor::new(bytes)).unwrap().0,
            attach
        );
        for msg in [
            FromGroup::Detached { slot: 4 },
            FromGroup::AttachFailed {
                slot: 5,
                text: "no".to_string(),
            },
        ] {
            let mut bytes = Vec::new();
            write_frame(&mut bytes, &msg, None).unwrap();
            assert_eq!(
                read_frame::<FromGroup>(&mut Cursor::new(bytes)).unwrap().0,
                msg
            );
        }
    }

    #[test]
    fn a_group_holds_sixteen_instances() {
        assert_eq!(MAX_GROUP_INSTANCES, 16);
    }

    // ----- the ARA messages --------------------------------------------------------------------

    use crate::ara::{MAX_ARA_JSON, MAX_ARA_PART, WireAraErrorKind};
    use atomik_plugin_ara::{
        AnalysisState, PlaybackRequest, RegionId, RegionSpec, SequenceId, SourceId, SourceSpec,
    };
    use std::path::PathBuf;

    fn ops() -> Vec<GraphOp> {
        vec![
            GraphOp::PutSource {
                id: SourceId(1),
                spec: SourceSpec {
                    persistent: "s1".into(),
                    name: "Source".into(),
                    path: PathBuf::from("a.wav"),
                    frames: 100,
                    rate: 48_000,
                    channels: 2,
                    dormant: false,
                },
            },
            GraphOp::PutRegion {
                id: RegionId(2),
                spec: RegionSpec {
                    modification: atomik_plugin_ara::ModificationId(3),
                    sequence: SequenceId(4),
                    mod_start: 5,
                    frames: 6,
                    play_start: 7,
                    name: "Clip".into(),
                    color: Some([1, 2, 3]),
                },
            },
            GraphOp::DropRegion { id: RegionId(2) },
        ]
    }

    fn to_group_round_trip(msg: &ToGroup, blob: Option<&[u8]>) -> (ToGroup, Option<Vec<u8>>) {
        let frame = to_group_frame(msg, blob).unwrap();
        let (slot, inner) = read_slot_frame(&mut Cursor::new(frame)).unwrap();
        assert_eq!(slot, GROUP_SLOT);
        read_to_group(inner).unwrap()
    }

    fn from_group_round_trip(msg: &FromGroup, blob: Option<&[u8]>) -> (FromGroup, Option<Vec<u8>>) {
        let frame = from_group_frame(msg, blob).unwrap();
        let (slot, inner) = read_slot_frame(&mut Cursor::new(frame)).unwrap();
        assert_eq!(slot, GROUP_SLOT);
        read_from_group(inner).unwrap()
    }

    #[test]
    fn every_ara_request_round_trips_with_its_blob() {
        for (msg, blob) in [
            (
                ToGroup::AraOpen {
                    id: 1,
                    plugin_file: "p.vst3".into(),
                    plugin_id: "abc".into(),
                    name: "Song".into(),
                    rate: 48_000,
                    folders: vec!["f".into()],
                },
                None,
            ),
            (ToGroup::AraApply { id: 2, ops: ops() }, None),
            (
                ToGroup::AraSetAccess {
                    id: 3,
                    source: 4,
                    on: true,
                },
                None,
            ),
            (ToGroup::AraStore { id: 5 }, None),
            (
                ToGroup::AraRestore {
                    id: 6,
                    ops: ops(),
                    archive_id: "x".into(),
                    bytes: 4,
                    parts: 1,
                },
                Some(&b"data"[..]),
            ),
            (ToGroup::AraBlobPart { id: 6, index: 1 }, Some(&b"more"[..])),
            (
                ToGroup::AraPreserving {
                    id: 7,
                    modification: 8,
                },
                None,
            ),
            (ToGroup::AraRequestAnalysis { id: 9, source: 1 }, None),
            (ToGroup::AraClose { id: 10 }, None),
            (
                ToGroup::Attach {
                    slot: 2,
                    plugin_file: "p".into(),
                    plugin_id: "i".into(),
                    block: "b".into(),
                    doorbell: "d".into(),
                    ara: Some(WireRoles {
                        known: 7,
                        assigned: 1,
                    }),
                },
                None,
            ),
        ] {
            let (got, got_blob) = to_group_round_trip(&msg, blob);
            assert_eq!(got, msg);
            assert_eq!(got_blob.as_deref(), blob);
        }
    }

    #[test]
    fn every_ara_answer_and_note_round_trips() {
        for (msg, blob) in [
            (
                FromGroup::AraOpened {
                    id: 1,
                    info: AraInfo {
                        factory_id: "f".into(),
                        name: "n".into(),
                        vendor: "v".into(),
                        version: "1".into(),
                        url: "u".into(),
                        generation: (4, 6),
                        archive_id: "a".into(),
                        compatible_archive_ids: vec!["old".into()],
                        transformations: 3,
                        content_types: vec![1, 2],
                    },
                    generation: 6,
                },
                None,
            ),
            (FromGroup::AraOk { id: 2 }, None),
            (
                FromGroup::AraApplied {
                    id: 3,
                    access_off: vec![1, 2],
                },
                None,
            ),
            (
                FromGroup::AraArchive {
                    id: 4,
                    bytes: 3,
                    parts: 1,
                },
                Some(&b"abc"[..]),
            ),
            (FromGroup::AraBlobPart { id: 4, index: 1 }, Some(&b"d"[..])),
            (
                FromGroup::AraPreserving {
                    id: 5,
                    value: Some(false),
                },
                None,
            ),
            (
                FromGroup::AraErr {
                    id: 6,
                    kind: WireAraErrorKind::Graph,
                    at: Some(3),
                    text: "why".into(),
                },
                None,
            ),
            (
                FromGroup::AraNote {
                    event: AraEvent::AnalysisProgress {
                        source: SourceId(1),
                        state: AnalysisState::Updated(0.5),
                    },
                },
                None,
            ),
            (
                FromGroup::AraNote {
                    event: AraEvent::Playback(PlaybackRequest::SetPosition(1.5)),
                },
                None,
            ),
        ] {
            let (got, got_blob) = from_group_round_trip(&msg, blob);
            assert_eq!(got, msg);
            assert_eq!(got_blob.as_deref(), blob);
        }
    }

    #[test]
    fn an_attach_without_roles_is_what_an_older_parent_sends() {
        let plain = ToGroup::Attach {
            slot: 1,
            plugin_file: "p".into(),
            plugin_id: "i".into(),
            block: "b".into(),
            doorbell: "d".into(),
            ara: None,
        };
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &plain, None).unwrap();
        let text = String::from_utf8_lossy(&bytes[4..]).into_owned();
        assert!(!text.contains("ara"), "the field is left out: {text}");
        let old = "{\"t\":\"Attach\",\"slot\":1,\"plugin_file\":\"p\",\"plugin_id\":\"i\",\"block\":\"b\",\"doorbell\":\"d\"}";
        let mut wire = (old.len() as u32).to_le_bytes().to_vec();
        wire.extend_from_slice(old.as_bytes());
        assert_eq!(read_to_group(wire).unwrap().0, plain);
    }

    #[test]
    fn a_blob_over_what_the_message_may_carry_is_refused_before_it_is_read() {
        // A part of an archive may carry up to MAX_ARA_PART; one more is refused, with no blob
        // bytes after the header: the refusal is of the header, not of a short stream.
        let json = format!(
            "{{\"t\":\"AraBlobPart\",\"id\":1,\"index\":1,\"blob\":{}}}",
            MAX_ARA_PART + 1
        );
        let mut wire = (json.len() as u32).to_le_bytes().to_vec();
        wire.extend_from_slice(json.as_bytes());
        let e = read_to_group(wire).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        // A request that carries no blob refuses any.
        let json = "{\"t\":\"AraApply\",\"id\":1,\"ops\":[],\"blob\":1}";
        let mut wire = (json.len() as u32).to_le_bytes().to_vec();
        wire.extend_from_slice(json.as_bytes());
        wire.push(0);
        let e = read_to_group(wire).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        // And the writer refuses the same before anything is built.
        let big = vec![0u8; MAX_ARA_PART + 1];
        assert!(to_group_frame(&ToGroup::AraBlobPart { id: 1, index: 1 }, Some(&big)).is_err());
        assert!(to_group_frame(&ToGroup::AraStore { id: 1 }, Some(b"x")).is_err());
        assert!(from_group_frame(&FromGroup::AraOk { id: 1 }, Some(b"x")).is_err());
    }

    #[test]
    fn json_over_the_bound_is_refused_by_its_length_alone() {
        // The length prefix names more than the bound and nothing follows: an allocation of
        // that size would have shown as an unexpected end of the stream, not as a refusal.
        let wire = ((MAX_ARA_JSON + 1) as u32).to_le_bytes().to_vec();
        let e = read_to_group(wire).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        let wire = ((MAX_REPLY_JSON_BYTES + 1) as u32).to_le_bytes().to_vec();
        let e = read_from_group(wire).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
        // The writer refuses a message whose JSON is over the bound.
        let many = vec![GraphOp::DropContext; MAX_ARA_JSON / 4];
        assert!(to_group_frame(&ToGroup::AraApply { id: 1, ops: many }, None).is_err());
        let text = "x".repeat(MAX_REPLY_JSON_BYTES + 1);
        let too_big = FromGroup::AraErr {
            id: 1,
            kind: WireAraErrorKind::Plugin,
            at: None,
            text,
        };
        assert!(from_group_frame(&too_big, None).is_err());
    }

    #[test]
    fn a_full_part_and_its_message_fit_one_slot_frame() {
        let part = vec![7u8; MAX_ARA_PART];
        let msg = ToGroup::AraBlobPart { id: 1, index: 1 };
        let (got, blob) = to_group_round_trip(&msg, Some(&part));
        assert_eq!(got, msg);
        assert_eq!(blob.map(|b| b.len()), Some(MAX_ARA_PART));
    }
}
