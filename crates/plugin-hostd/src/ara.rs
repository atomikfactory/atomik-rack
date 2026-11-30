//! The ARA document of a group child: the child's side of an ARA session.
//!
//! A group child that was opened with `ToGroup::AraOpen` holds one ARA document of one plugin
//! ([`AraChild`]) and every instance of that plugin bound to it (the editor instance and up to
//! two render instances). The child's main thread is the plugin's main thread and so the
//! document's model thread: every call on the document controller, and the creation and the
//! destruction of the instances bound to it, happen there.
//!
//! * **Notifications.** The ticker calls `notifyModelUpdates` on every tick (outside edit cycles:
//!   a request is carried out whole between two events) and what the plugin reported goes to the
//!   parent as notes. Before the reply of every request the child does the same, so the parent
//!   sees a change before the answer to the call that caused it. Analysis progress is thinned to
//!   what a user can see: one update per source per few ticks, the last one of a tick.
//! * **Sources.** The plugin reads a source through [`FolderOpener`]: a `WavStreamReader` per
//!   reader, on the plugin's own threads. A path that is not inside one of the folders the parent
//!   named at open is refused.
//! * **Large blobs.** An archive is received and sent in parts (see
//!   `atomik_plugin_ipc::ara`); the size is checked against the bound before the first part is
//!   taken.

use crate::driver::TickVote;
use atomik_audio_file::WavStreamReader;
use atomik_plugin_ara::{
    AnalysisState, AraAnswer, AraDocument, AraError, AraEvent, GraphOp, LocalAraDocument,
    ModificationId, RegionId, SequenceId, SourceId, SourceOpener, SourceRead, SourceSpec,
};
use atomik_plugin_host::{AraBinding, AraDocumentId, AraRegionRef, AraRoles, AraSequenceRef};
use atomik_plugin_ipc::ara::{
    BlobAssembler, MAX_ARA_ARCHIVE, MAX_ARA_FOLDERS, check_ops, check_path, check_text, part_count,
    parts_of, wire_ara_error,
};
use atomik_plugin_ipc::{FromGroup, ToGroup, WireRoles};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// How many ticks pass between two progress updates of one source that the child forwards.
const UPDATE_TICKS: u32 = 6;

/// Opens the audio of a source for the plugin's readers: the file must lie inside one of the
/// folders the parent named.
pub struct FolderOpener {
    folders: Vec<PathBuf>,
}

impl FolderOpener {
    /// An opener for `folders`. A folder that cannot be resolved (it does not exist) allows
    /// nothing.
    pub fn new(folders: &[PathBuf]) -> Self {
        Self {
            folders: folders
                .iter()
                .filter_map(|f| std::fs::canonicalize(f).ok())
                .collect(),
        }
    }

    /// The canonical path of `path` when it lies inside an allowed folder.
    fn allow(&self, path: &Path) -> io::Result<PathBuf> {
        let real = std::fs::canonicalize(path)?;
        if self.folders.iter().any(|f| real.starts_with(f)) {
            Ok(real)
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "the source is outside the folders the song allows",
            ))
        }
    }
}

struct WavRead {
    reader: WavStreamReader,
    scratch: Vec<Vec<f32>>,
}

impl SourceRead for WavRead {
    fn read(&mut self, position: u64, out: &mut [&mut [f32]]) -> io::Result<()> {
        let want = out.first().map_or(0, |c| c.len());
        for c in &mut self.scratch {
            c.resize(want, 0.0);
        }
        self.reader
            .read_frames(position, &mut self.scratch)
            .map_err(|e| io::Error::other(e.to_string()))?;
        for (to, from) in out.iter_mut().zip(&self.scratch) {
            to.copy_from_slice(from);
        }
        Ok(())
    }
}

impl SourceOpener for FolderOpener {
    fn open(&self, source: &SourceSpec) -> io::Result<Box<dyn SourceRead>> {
        let path = self.allow(&source.path)?;
        let reader = WavStreamReader::open(&path).map_err(|e| io::Error::other(e.to_string()))?;
        if reader.channel_count() != usize::from(source.channels) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the file does not have the source's channels",
            ));
        }
        let scratch = vec![Vec::new(); reader.channel_count()];
        Ok(Box::new(WavRead { reader, scratch }))
    }
}

/// An archive that is still arriving for a restore.
struct PendingRestore {
    id: u64,
    ops: Vec<GraphOp>,
    archive_id: String,
    parts: BlobAssembler,
}

/// What the child answers: frames for slot 0, the first with the blob (when it has one) and the
/// rest as they come.
pub type Frames = Vec<(FromGroup, Option<Vec<u8>>)>;

/// The ARA document of the child and what goes with it.
pub struct AraChild {
    doc: LocalAraDocument,
    /// The last ticks since an analysis update of a source was forwarded.
    quiet: BTreeMap<u64, u32>,
    restore: Option<PendingRestore>,
    closed: bool,
    /// Fast ticks while the plugin has something to say or a request just came; slow otherwise.
    vote: TickVote,
}

/// What the child holds for the instance of a slot: while it lives the document stays.
pub type Guard = atomik_plugin_ara::BindGuard;

impl AraChild {
    /// Opens the document: `doc` is already made over the plugin's factory.
    pub fn new(doc: LocalAraDocument) -> Self {
        Self {
            doc,
            quiet: BTreeMap::new(),
            restore: None,
            closed: false,
            vote: TickVote::new(),
        }
    }

    /// What the plugin's factory says of itself.
    pub fn info(&self) -> &atomik_plugin_host::AraInfo {
        self.doc.info()
    }

    /// The API generation agreed with the plugin.
    pub fn generation(&self) -> u32 {
        self.doc.generation()
    }

    /// The id instances are bound by.
    pub fn id(&self) -> AraDocumentId {
        self.doc.id()
    }

    /// A guard for an instance about to be bound.
    pub fn guard(&mut self) -> Guard {
        self.doc.controller().bind_guard()
    }

    /// The handle of a region for an instance.
    pub fn region_handle(&self, region: u64) -> Option<AraRegionRef> {
        self.doc.region_handle(RegionId(region))
    }

    /// The handle of a region sequence (a track) for an instance.
    pub fn sequence_handle(&self, sequence: u64) -> Option<AraSequenceRef> {
        self.doc.sequence_handle(SequenceId(sequence))
    }

    /// The binding of an instance with `roles`, or why it cannot be made.
    pub fn binding(&self, roles: WireRoles) -> Result<AraBinding, String> {
        let known = AraRoles::from_bits(roles.known).ok_or("a role the child does not know")?;
        let assigned =
            AraRoles::from_bits(roles.assigned).ok_or("a role the child does not know")?;
        let binding = AraBinding {
            document: self.id(),
            known,
            assigned,
        };
        match binding.problem() {
            Some(text) => Err(text.to_string()),
            None => Ok(binding),
        }
    }

    /// What the plugin reported since the last call, as frames: progress thinned, everything
    /// else as it came.
    pub fn notes(&mut self, ticked: bool) -> Frames {
        if self.closed {
            return Vec::new();
        }
        let events = self.doc.poll();
        if ticked {
            for quiet in self.quiet.values_mut() {
                *quiet = quiet.saturating_add(1);
            }
        }
        let mut out: Vec<AraEvent> = Vec::new();
        for event in events {
            if let AraEvent::AnalysisProgress {
                source,
                state: AnalysisState::Updated(_),
            } = &event
            {
                // The last update of a source in this batch replaces the ones before it.
                if let Some(at) = out.iter().position(|e| {
                    matches!(e, AraEvent::AnalysisProgress { source: s, state: AnalysisState::Updated(_) } if s == source)
                }) {
                    out.remove(at);
                }
            }
            out.push(event);
        }
        let mut frames = Frames::new();
        for event in out {
            if let AraEvent::AnalysisProgress { source, state } = &event {
                match state {
                    AnalysisState::Updated(_) => {
                        let quiet = self.quiet.entry(source.0).or_insert(UPDATE_TICKS);
                        if *quiet < UPDATE_TICKS {
                            continue;
                        }
                        *quiet = 0;
                    }
                    AnalysisState::Started | AnalysisState::Completed => {
                        self.quiet.insert(source.0, UPDATE_TICKS);
                    }
                }
            }
            frames.push((FromGroup::AraNote { event }, None));
        }
        // A request that just came, or a plugin that is talking, keeps the ticks quick.
        self.vote.set(!ticked || !frames.is_empty());
        frames
    }

    /// Carries out a request and says what to send back: the notes first, then the answer.
    pub fn handle(&mut self, msg: ToGroup, blob: Option<Vec<u8>>) -> Frames {
        let mut frames = Frames::new();
        let (id, outcome) = self.carry_out(msg, blob);
        frames.extend(self.notes(false));
        match outcome {
            Outcome::Wait => {}
            Outcome::Reply(reply) => frames.extend(reply),
            Outcome::Failed(e) => frames.push(error_frame(id, &e)),
        }
        frames
    }

    fn carry_out(&mut self, msg: ToGroup, blob: Option<Vec<u8>>) -> (u64, Outcome) {
        if self.closed {
            let id = request_id(&msg);
            return (
                id,
                Outcome::Failed(AraError::Failed("the document is closed".into())),
            );
        }
        match msg {
            ToGroup::AraApply { id, ops } => {
                if self.restore.is_some() {
                    return (id, busy());
                }
                if let Err(text) = check_ops(&ops) {
                    return (id, Outcome::Failed(AraError::Invalid(text)));
                }
                (id, self.run(|d| d.begin_apply(ops), id))
            }
            ToGroup::AraSetAccess { id, source, on } => {
                if self.restore.is_some() {
                    return (id, busy());
                }
                (
                    id,
                    self.run(|d| d.begin_set_access(SourceId(source), on), id),
                )
            }
            ToGroup::AraStore { id } => {
                if self.restore.is_some() {
                    return (id, busy());
                }
                (id, self.run(AraDocument::begin_store, id))
            }
            ToGroup::AraPreserving { id, modification } => (
                id,
                self.run(|d| d.begin_preserving(ModificationId(modification)), id),
            ),
            ToGroup::AraRequestAnalysis { id, source } => (
                id,
                self.run(|d| d.begin_request_analysis(SourceId(source)), id),
            ),
            ToGroup::AraClose { id } => {
                let outcome = self.run(AraDocument::begin_close, id);
                if matches!(outcome, Outcome::Reply(_)) {
                    self.closed = true;
                }
                (id, outcome)
            }
            ToGroup::AraRestore {
                id,
                ops,
                archive_id,
                bytes,
                parts,
            } => (
                id,
                self.begin_restore(id, ops, archive_id, bytes, parts, blob),
            ),
            ToGroup::AraBlobPart { id, index } => (id, self.restore_part(id, index, blob)),
            ToGroup::Attach { .. } | ToGroup::AraOpen { .. } => (
                0,
                Outcome::Failed(AraError::Invalid(
                    "not a request of an open document".into(),
                )),
            ),
        }
    }

    fn begin_restore(
        &mut self,
        id: u64,
        ops: Vec<GraphOp>,
        archive_id: String,
        bytes: u64,
        parts: u32,
        blob: Option<Vec<u8>>,
    ) -> Outcome {
        if self.restore.is_some() {
            return busy();
        }
        if let Err(text) = check_ops(&ops).and_then(|()| check_text("an archive id", &archive_id)) {
            return Outcome::Failed(AraError::Invalid(text));
        }
        let mut assembler = match BlobAssembler::new(bytes, parts) {
            Ok(a) => a,
            Err(text) => return Outcome::Failed(AraError::Invalid(text)),
        };
        let Some(blob) = blob else {
            return Outcome::Failed(AraError::Invalid(
                "a restore came without its archive".into(),
            ));
        };
        if let Err(text) = assembler.push(0, &blob) {
            return Outcome::Failed(AraError::Invalid(text));
        }
        self.restore = Some(PendingRestore {
            id,
            ops,
            archive_id,
            parts: assembler,
        });
        self.finish_restore()
    }

    fn restore_part(&mut self, id: u64, index: u32, blob: Option<Vec<u8>>) -> Outcome {
        let Some(pending) = self.restore.as_mut().filter(|p| p.id == id) else {
            return Outcome::Failed(AraError::Invalid(
                "a part of an archive nobody asked for".into(),
            ));
        };
        let blob = blob.unwrap_or_default();
        if let Err(text) = pending.parts.push(index, &blob) {
            self.restore = None;
            return Outcome::Failed(AraError::Invalid(text));
        }
        self.finish_restore()
    }

    /// Carries out the restore when its archive is whole; otherwise waits for the next part.
    fn finish_restore(&mut self) -> Outcome {
        let complete = self.restore.as_ref().is_some_and(|p| p.parts.is_complete());
        if !complete {
            return Outcome::Wait;
        }
        let Some(PendingRestore {
            id,
            ops,
            archive_id,
            parts,
        }) = self.restore.take()
        else {
            return Outcome::Wait;
        };
        let archive = match parts.finish() {
            Ok(a) => a,
            Err(text) => return Outcome::Failed(AraError::Invalid(text)),
        };
        self.run(move |d| d.begin_restore(ops, archive, archive_id), id)
    }

    /// Begins a call on the document, takes its answer (a local document answers at once) and
    /// turns it into frames.
    fn run(
        &mut self,
        begin: impl FnOnce(&mut LocalAraDocument) -> atomik_plugin_ara::CallId,
        id: u64,
    ) -> Outcome {
        let call = begin(&mut self.doc);
        let answer = self
            .doc
            .poll_call(call)
            .unwrap_or_else(|| Err(AraError::Failed("the document gave no answer".into())));
        match answer {
            Err(e) => Outcome::Failed(e),
            Ok(AraAnswer::Done) => Outcome::Reply(vec![(FromGroup::AraOk { id }, None)]),
            Ok(AraAnswer::Applied(outcome)) => Outcome::Reply(vec![(
                FromGroup::AraApplied {
                    id,
                    access_off: outcome.access_off.iter().map(|s| s.0).collect(),
                },
                None,
            )]),
            Ok(AraAnswer::Preserving(value)) => {
                Outcome::Reply(vec![(FromGroup::AraPreserving { id, value }, None)])
            }
            Ok(AraAnswer::Archive(bytes)) => archive_frames(id, bytes),
        }
    }
}

/// What carrying out a request came to.
enum Outcome {
    /// Frames to send after the notes.
    Reply(Frames),
    /// The request failed.
    Failed(AraError),
    /// Nothing to send yet: the request waits for more parts of its blob.
    Wait,
}

fn busy() -> Outcome {
    Outcome::Failed(AraError::Invalid(
        "an archive is still arriving for a restore".into(),
    ))
}

/// The frames of an archive: the header with the first part, then the others.
fn archive_frames(id: u64, bytes: Vec<u8>) -> Outcome {
    if bytes.len() > MAX_ARA_ARCHIVE {
        return Outcome::Failed(AraError::Invalid(format!(
            "an archive of {} bytes is over the limit of {MAX_ARA_ARCHIVE}",
            bytes.len()
        )));
    }
    let mut frames = Frames::new();
    for (i, part) in parts_of(&bytes).enumerate() {
        let part = Some(part.to_vec());
        if i == 0 {
            frames.push((
                FromGroup::AraArchive {
                    id,
                    bytes: bytes.len() as u64,
                    parts: part_count(bytes.len()),
                },
                part,
            ));
        } else {
            frames.push((
                FromGroup::AraBlobPart {
                    id,
                    index: u32::try_from(i).unwrap_or(u32::MAX),
                },
                part,
            ));
        }
    }
    Outcome::Reply(frames)
}

/// The failure frame of a request.
pub fn error_frame(id: u64, e: &AraError) -> (FromGroup, Option<Vec<u8>>) {
    let (kind, at, text) = wire_ara_error(e);
    (FromGroup::AraErr { id, kind, at, text }, None)
}

/// The id of a request (0 for a message that is not one).
fn request_id(msg: &ToGroup) -> u64 {
    match msg {
        ToGroup::AraOpen { id, .. }
        | ToGroup::AraApply { id, .. }
        | ToGroup::AraSetAccess { id, .. }
        | ToGroup::AraStore { id }
        | ToGroup::AraRestore { id, .. }
        | ToGroup::AraBlobPart { id, .. }
        | ToGroup::AraPreserving { id, .. }
        | ToGroup::AraRequestAnalysis { id, .. }
        | ToGroup::AraClose { id } => *id,
        ToGroup::Attach { .. } => 0,
    }
}

/// Checks the arguments of `AraOpen` against the bounds.
///
/// # Errors
/// The text names the bound the message is over.
pub fn check_open(
    plugin_file: &str,
    plugin_id: &str,
    name: &str,
    folders: &[String],
) -> Result<(), String> {
    check_path("the plugin file", plugin_file)?;
    check_text("the plugin id", plugin_id)?;
    check_text("the document name", name)?;
    if folders.len() > MAX_ARA_FOLDERS {
        return Err(format!(
            "{} folders, over the limit of {MAX_ARA_FOLDERS}",
            folders.len()
        ));
    }
    for folder in folders {
        check_path("a folder", folder)?;
    }
    Ok(())
}
