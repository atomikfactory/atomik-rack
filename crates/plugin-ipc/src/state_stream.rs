//! A plugin state larger than one control frame, travelling in chunks.
//!
//! A state that fits one frame ([`MAX_FRAME_BYTES`], 64 MiB) travels as it always did: the
//! [`ToChild::RestoreState`] or [`FromChild::State`] frame with the state as its blob. A larger
//! one (up to [`MAX_STATE_BYTES`]) is a **stream** of frames:
//!
//! ```text
//! RestoreStateBegin { id, total }      (State: StateBegin { id, total })
//! StateChunk { id, offset } + blob     one or more, in order, each at most STATE_CHUNK_BYTES
//! ```
//!
//! The chunks add up to exactly `total` bytes, the first at offset 0 and each next one at the
//! offset where the one before ended. The receiving side puts them together with a
//! [`StateAssembler`] right behind its frame reader and hands the rest of its code the message it
//! always got (`RestoreState` or `State` with the whole state as its blob), so nothing else knows
//! about chunks.
//!
//! Nothing in a stream is trusted. The total is checked against [`MAX_STATE_BYTES`] before
//! anything is held, each chunk against its own bound before it is read (see
//! [`ToChild::blob_limit`] and [`FromChild::blob_limit`]), and the memory grows only as bytes
//! arrive, with an allocation failure answered as a refusal, never an abort. A stream that breaks
//! a rule is refused ([`Step::Refused`]): the partial state is dropped and the receiver goes on
//! with the next frame, so a malformed state never ends the child (nor the app).

use crate::frame::write_frame_with;
use crate::layout::MAX_FRAME_BYTES;
use crate::message::{FromChild, ToChild};
use serde::Serialize;
use std::io::{self, Write};

/// Largest plugin state that can travel, in bytes. The same figure as the per-plugin cap of the
/// project (`atomik_model::MAX_PLUGIN_STATE_BYTES`).
pub const MAX_STATE_BYTES: u64 = 2 << 30;
/// Largest blob of one chunk, in bytes.
pub const STATE_CHUNK_BYTES: usize = 16 << 20;

/// What a message is in a state stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The head of a stream: its request id and the size of the state.
    Begin {
        /// The request the state belongs to.
        id: u64,
        /// The size of the whole state, in bytes.
        total: u64,
    },
    /// One chunk: the request and where the chunk starts in the state.
    Chunk {
        /// The request the chunk belongs to.
        id: u64,
        /// The offset of the chunk's first byte.
        offset: u64,
    },
    /// Anything else.
    Other,
}

/// A message type that can carry a state stream.
pub trait Streamed: Sized {
    /// What the message is in a stream.
    fn part(&self) -> Part;
    /// The message a finished stream stands for: the whole state is its blob.
    fn whole(id: u64) -> Self;
}

impl Streamed for ToChild {
    fn part(&self) -> Part {
        match self {
            ToChild::RestoreStateBegin { id, total } => Part::Begin {
                id: *id,
                total: *total,
            },
            ToChild::StateChunk { id, offset } => Part::Chunk {
                id: *id,
                offset: *offset,
            },
            _ => Part::Other,
        }
    }

    fn whole(id: u64) -> Self {
        ToChild::RestoreState { id }
    }
}

impl Streamed for FromChild {
    fn part(&self) -> Part {
        match self {
            FromChild::StateBegin { id, total } => Part::Begin {
                id: *id,
                total: *total,
            },
            FromChild::StateChunk { id, offset } => Part::Chunk {
                id: *id,
                offset: *offset,
            },
            _ => Part::Other,
        }
    }

    fn whole(id: u64) -> Self {
        FromChild::State { id }
    }
}

/// What the assembler made of one frame.
#[derive(Debug, PartialEq)]
pub enum Step<M> {
    /// A message for the code behind the reader: any frame that is not part of a stream, or the
    /// whole state a stream came to.
    Message(M, Option<Vec<u8>>),
    /// A part of a stream that is not finished.
    Pending,
    /// The stream of this request broke a rule: its partial state is dropped.
    Refused {
        /// The request the stream belonged to.
        id: u64,
        /// What was wrong.
        why: String,
    },
    /// A part of a stream the assembler does not hold (its head was refused, or it never
    /// came): dropped.
    Ignored,
}

struct Partial {
    id: u64,
    total: u64,
    bytes: Vec<u8>,
}

/// Puts the chunks of one state stream together. One stream at a time: frames that are not
/// part of a stream pass through while one is open.
#[derive(Default)]
pub struct StateAssembler {
    partial: Option<Partial>,
}

impl StateAssembler {
    /// A new assembler with no stream open.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a stream is open.
    pub fn is_open(&self) -> bool {
        self.partial.is_some()
    }

    /// Takes the next frame read off the channel.
    pub fn push<M: Streamed>(&mut self, msg: M, blob: Option<Vec<u8>>) -> Step<M> {
        match msg.part() {
            Part::Other => Step::Message(msg, blob),
            Part::Begin { id, total } => self.begin(id, total, blob.is_some()),
            Part::Chunk { id, offset } => self.chunk(id, offset, blob),
        }
    }

    fn begin<M: Streamed>(&mut self, id: u64, total: u64, has_blob: bool) -> Step<M> {
        if let Some(old) = self.partial.take() {
            return Step::Refused {
                id: old.id,
                why: format!(
                    "a new state stream began after {} of {} bytes of the last",
                    old.bytes.len(),
                    old.total
                ),
            };
        }
        if has_blob {
            return Step::Refused {
                id,
                why: "the head of a state stream carries no bytes".to_owned(),
            };
        }
        if total == 0 || total > MAX_STATE_BYTES {
            return Step::Refused {
                id,
                why: format!("a state of {total} bytes is outside 1..={MAX_STATE_BYTES}"),
            };
        }
        self.partial = Some(Partial {
            id,
            total,
            bytes: Vec::new(),
        });
        Step::Pending
    }

    fn chunk<M: Streamed>(&mut self, id: u64, offset: u64, blob: Option<Vec<u8>>) -> Step<M> {
        let Some(partial) = self.partial.as_mut() else {
            return Step::Ignored;
        };
        let stream = partial.id;
        match Self::accept(partial, id, offset, blob) {
            Ok(true) => {
                let done = self.partial.take().map(|p| p.bytes).unwrap_or_default();
                Step::Message(M::whole(id), Some(done))
            }
            Ok(false) => Step::Pending,
            Err(why) => {
                self.partial = None;
                Step::Refused { id: stream, why }
            }
        }
    }

    /// Adds one chunk to `partial`: true when the state is whole now.
    fn accept(
        partial: &mut Partial,
        id: u64,
        offset: u64,
        blob: Option<Vec<u8>>,
    ) -> Result<bool, String> {
        if partial.id != id {
            return Err(format!(
                "a chunk of request {id} came inside the stream of {}",
                partial.id
            ));
        }
        let Some(blob) = blob.filter(|b| !b.is_empty() && b.len() <= STATE_CHUNK_BYTES) else {
            return Err(format!(
                "a chunk at {offset} is empty or over {STATE_CHUNK_BYTES} bytes"
            ));
        };
        let held = partial.bytes.len() as u64;
        if offset != held {
            return Err(format!("a chunk at {offset} came where {held} was due"));
        }
        if held + blob.len() as u64 > partial.total {
            return Err(format!(
                "the chunks are more than the {} bytes said",
                partial.total
            ));
        }
        if partial.bytes.try_reserve(blob.len()).is_err() {
            return Err("no memory for the state".to_owned());
        }
        partial.bytes.extend_from_slice(&blob);
        Ok(partial.bytes.len() as u64 == partial.total)
    }
}

/// The frames of a state sent as a stream: the head, then the chunks.
fn stream_frames<'a, M: Serialize + 'a>(
    state: &'a [u8],
    begin: M,
    chunk: impl Fn(u64) -> M + 'a,
) -> impl Iterator<Item = (M, Option<&'a [u8]>)> + 'a {
    let head = std::iter::once((begin, None));
    let chunks = state
        .chunks(STATE_CHUNK_BYTES)
        .enumerate()
        .map(move |(i, piece)| (chunk((i * STATE_CHUNK_BYTES) as u64), Some(piece)));
    head.chain(chunks)
}

/// Whether a state of `len` bytes needs a stream (it does not fit one frame).
pub fn needs_stream(len: usize) -> bool {
    len > MAX_FRAME_BYTES
}

/// Writes the frames of the request `RestoreState { id }` with `state` as its bytes, one write
/// call per frame through `emit` (each is a whole encoded frame: the caller may queue it as it
/// is). A state that fits a frame is one frame; a larger one is a stream.
///
/// # Errors
/// A state over [`MAX_STATE_BYTES`] is `InvalidData`; `emit` failing ends the writing with its
/// error.
pub fn restore_frames(
    id: u64,
    state: &[u8],
    mut emit: impl FnMut(Vec<u8>) -> io::Result<()>,
) -> io::Result<()> {
    let encode = |msg: &ToChild, blob: Option<&[u8]>| {
        let mut bytes = Vec::new();
        write_frame_with(&mut bytes, msg, blob, MAX_FRAME_BYTES)?;
        Ok::<_, io::Error>(bytes)
    };
    check_len(state.len())?;
    if !needs_stream(state.len()) {
        return emit(encode(&ToChild::RestoreState { id }, Some(state))?);
    }
    let begin = ToChild::RestoreStateBegin {
        id,
        total: state.len() as u64,
    };
    for (msg, blob) in stream_frames(state, begin, move |offset| ToChild::StateChunk {
        id,
        offset,
    }) {
        emit(encode(&msg, blob)?)?;
    }
    Ok(())
}

/// Writes the answer `State { id }` with `state` as its bytes to `out`: one frame for a state
/// that fits one, a stream for a larger one. `json_limit` is the bound of the JSON of a frame
/// (see [`write_frame_with`]).
///
/// # Errors
/// A state over [`MAX_STATE_BYTES`] is `InvalidData`, before anything is written; `out` failing
/// ends the writing with its error.
pub fn write_state_reply(
    out: &mut impl Write,
    id: u64,
    state: &[u8],
    json_limit: usize,
) -> io::Result<()> {
    check_len(state.len())?;
    if !needs_stream(state.len()) {
        return write_frame_with(out, &FromChild::State { id }, Some(state), json_limit);
    }
    let begin = FromChild::StateBegin {
        id,
        total: state.len() as u64,
    };
    for (msg, blob) in stream_frames(state, begin, move |offset| FromChild::StateChunk {
        id,
        offset,
    }) {
        write_frame_with(out, &msg, blob, json_limit)?;
    }
    Ok(())
}

fn check_len(len: usize) -> io::Result<()> {
    if len as u64 > MAX_STATE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("a state of {len} bytes is over the limit of {MAX_STATE_BYTES}"),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::read_frame;
    use std::io::Cursor;

    fn state(len: usize) -> Vec<u8> {
        let mut v = vec![0xA5u8; len];
        for at in (0..len).step_by(STATE_CHUNK_BYTES) {
            v[at] = (at / STATE_CHUNK_BYTES) as u8;
        }
        if let Some(last) = v.last_mut() {
            *last = 0x5A;
        }
        v
    }

    /// Writes `state` as a reply, reads the frames back and assembles them.
    fn round_trip(len: usize) -> (usize, Vec<u8>) {
        let bytes = state(len);
        let mut wire = Vec::new();
        write_state_reply(&mut wire, 9, &bytes, 1 << 20).unwrap();
        let mut frames = 0;
        let mut asm = StateAssembler::new();
        let mut r = Cursor::new(wire);
        loop {
            let Ok((msg, blob)) = read_frame::<FromChild>(&mut r) else {
                panic!("the stream ended before the state was whole");
            };
            frames += 1;
            match asm.push(msg, blob) {
                Step::Pending => {}
                Step::Message(FromChild::State { id }, Some(done)) => {
                    assert_eq!(id, 9);
                    assert_eq!(done, bytes);
                    return (frames, done);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn an_empty_state_and_one_frame_exactly_are_one_frame_each() {
        assert_eq!(round_trip(0).0, 1);
        assert_eq!(round_trip(1).0, 1);
        assert_eq!(round_trip(MAX_FRAME_BYTES).0, 1);
    }

    #[test]
    fn one_byte_over_a_frame_is_a_stream_of_chunks() {
        let (frames, _) = round_trip(MAX_FRAME_BYTES + 1);
        // The head, four full chunks and the one byte.
        assert_eq!(frames, 1 + MAX_FRAME_BYTES / STATE_CHUNK_BYTES + 1);
    }

    fn head(id: u64, total: u64) -> (FromChild, Option<Vec<u8>>) {
        (FromChild::StateBegin { id, total }, None)
    }

    fn chunk(id: u64, offset: u64, len: usize) -> (FromChild, Option<Vec<u8>>) {
        (FromChild::StateChunk { id, offset }, Some(vec![1; len]))
    }

    fn feed(asm: &mut StateAssembler, (m, b): (FromChild, Option<Vec<u8>>)) -> Step<FromChild> {
        asm.push(m, b)
    }

    #[test]
    fn a_total_over_the_bound_or_zero_is_refused_and_holds_nothing() {
        let mut asm = StateAssembler::new();
        for total in [0, MAX_STATE_BYTES + 1] {
            assert!(matches!(
                feed(&mut asm, head(3, total)),
                Step::Refused { id: 3, .. }
            ));
            assert!(!asm.is_open());
        }
        // Its chunks, which come anyway, are ignored.
        assert_eq!(feed(&mut asm, chunk(3, 0, 8)), Step::Ignored);
    }

    #[test]
    fn a_chunk_out_of_order_over_the_total_or_of_another_request_refuses_the_stream() {
        let cases: [(u64, usize, u64); 3] = [(1, 8, 7), (1, 200, 0), (2, 8, 0)];
        for (id, len, offset) in cases {
            let mut asm = StateAssembler::new();
            assert_eq!(feed(&mut asm, head(1, 100)), Step::Pending);
            let step = feed(&mut asm, chunk(id, offset, len));
            assert!(matches!(step, Step::Refused { id: 1, .. }), "{step:?}");
            assert!(!asm.is_open());
            // The assembler takes the next stream.
            assert_eq!(feed(&mut asm, head(4, 10)), Step::Pending);
        }
    }

    #[test]
    fn a_chunk_without_bytes_or_over_the_chunk_bound_is_refused() {
        let mut asm = StateAssembler::new();
        assert_eq!(feed(&mut asm, head(1, 100)), Step::Pending);
        let none = asm.push(FromChild::StateChunk { id: 1, offset: 0 }, None);
        assert!(matches!(none, Step::Refused { id: 1, .. }));
        assert_eq!(feed(&mut asm, head(1, MAX_STATE_BYTES)), Step::Pending);
        let big = feed(&mut asm, chunk(1, 0, STATE_CHUNK_BYTES + 1));
        assert!(matches!(big, Step::Refused { id: 1, .. }));
    }

    #[test]
    fn a_new_head_inside_a_stream_refuses_the_old_one() {
        let mut asm = StateAssembler::new();
        assert_eq!(feed(&mut asm, head(1, 100)), Step::Pending);
        assert_eq!(feed(&mut asm, chunk(1, 0, 10)), Step::Pending);
        let step = feed(&mut asm, head(2, 50));
        assert!(matches!(step, Step::Refused { id: 1, .. }), "{step:?}");
    }

    #[test]
    fn other_frames_pass_through_while_a_stream_is_open() {
        let mut asm = StateAssembler::new();
        assert_eq!(feed(&mut asm, head(1, 20)), Step::Pending);
        assert_eq!(
            asm.push(FromChild::StateDirty, None),
            Step::Message(FromChild::StateDirty, None)
        );
        assert_eq!(feed(&mut asm, chunk(1, 0, 10)), Step::Pending);
        assert_eq!(
            feed(&mut asm, chunk(1, 10, 10)),
            Step::Message(FromChild::State { id: 1 }, Some(vec![1; 20]))
        );
    }

    #[test]
    fn a_state_over_the_bound_is_not_written() {
        // A slice cannot be made that long; the check is on the length alone.
        assert!(check_len(MAX_STATE_BYTES as usize).is_ok());
        assert!(check_len(MAX_STATE_BYTES as usize + 1).is_err());
    }

    #[test]
    fn restore_frames_emit_whole_frames_a_reader_reads_back() {
        let bytes = state(MAX_FRAME_BYTES + 1);
        let mut frames: Vec<Vec<u8>> = Vec::new();
        restore_frames(5, &bytes, |f| {
            frames.push(f);
            Ok(())
        })
        .unwrap();
        let mut asm = StateAssembler::new();
        let mut out = None;
        for f in frames {
            let (msg, blob) = read_frame::<ToChild>(&mut Cursor::new(f)).unwrap();
            if let Step::Message(ToChild::RestoreState { id: 5 }, Some(b)) = asm.push(msg, blob) {
                out = Some(b);
            }
        }
        assert_eq!(out.as_deref(), Some(&bytes[..]));
        let mut one = Vec::new();
        restore_frames(6, &bytes[..10], |f| {
            one.push(f);
            Ok(())
        })
        .unwrap();
        assert_eq!(one.len(), 1);
    }
}
