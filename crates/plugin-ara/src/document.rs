//! The document seam: what the owner of an ARA document calls, whether the plug-in lives in this
//! process ([`LocalAraDocument`]) or in a child process (the sandbox's `RemoteAraDocument`).
//!
//! Every call that reaches the plug-in is *begin and poll*: `begin_*` returns a [`CallId`] at
//! once and [`AraDocument::poll_call`] gives the answer when it is there. A document in this
//! process answers every call before `begin_*` returns; one in another process answers when its
//! child has. Either way the owner polls from its main thread each frame and never waits for a
//! plug-in that is busy.
//!
//! What the plug-in reported (changes, progress, transport requests) comes from
//! [`AraDocument::poll`]. A document in another process delivers an event **before** the answer
//! of the call that caused it, so the owner sees the change first.
//!
//! The graph the plug-in holds ([`AraDocument::graph`]) is the one the answered edits made. A
//! lost process leaves the last one; its state in the plug-in is gone with it.

use crate::access::SourceOpener;
use crate::controller::{ApplyOutcome, DocumentController};
use crate::error::AraError;
use crate::events::AraEvent;
use crate::graph::{GraphOp, GraphSpec, ModificationId, RegionId, SequenceId, SourceId};
use crate::host::{AraHost, DocumentConfig};
use atomik_plugin_host::{AraDocumentId, AraFactoryHandle, AraInfo, AraRegionRef, AraSequenceRef};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Names a call that was begun, for [`AraDocument::poll_call`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CallId(pub u64);

/// What a call answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AraAnswer {
    /// Done, with nothing to say.
    Done,
    /// An edit cycle (or a restore) is done: the sources whose sample access it switched off and
    /// that live on, which the owner switches on again.
    Applied(ApplyOutcome),
    /// The document's archive.
    Archive(Vec<u8>),
    /// Whether a modification leaves its source's signal as it is; none when the plug-in cannot
    /// say.
    Preserving(Option<bool>),
}

/// One ARA document of one plug-in, driven from the owner's main thread. See the module docs.
pub trait AraDocument {
    /// What the plug-in's factory says of itself.
    fn info(&self) -> &AraInfo;
    /// The id an instance's `AraBinding` names this document with.
    fn id(&self) -> AraDocumentId;
    /// The API generation agreed with the plug-in.
    fn generation(&self) -> u32;
    /// The graph the plug-in holds: what the answered edits made.
    fn graph(&self) -> &GraphSpec;
    /// The handle an instance of this document is told to render a region by.
    fn region_handle(&self, region: RegionId) -> Option<AraRegionRef>;
    /// The handle an editor instance of this document is told a track (region sequence) by.
    fn sequence_handle(&self, sequence: SequenceId) -> Option<AraSequenceRef>;

    /// Sends `ops` as one edit cycle.
    fn begin_apply(&mut self, ops: Vec<GraphOp>) -> CallId;
    /// Lets the plug-in read the samples of a source, or stops it.
    fn begin_set_access(&mut self, source: SourceId, on: bool) -> CallId;
    /// Stores the whole document: the answer is [`AraAnswer::Archive`].
    fn begin_store(&mut self) -> CallId;
    /// Makes the graph (`ops`) and restores the plug-in's state from an archive written under
    /// `archive_id`, in one edit cycle.
    fn begin_restore(&mut self, ops: Vec<GraphOp>, archive: Vec<u8>, archive_id: String) -> CallId;
    /// Asks whether a modification preserves its source's signal.
    fn begin_preserving(&mut self, modification: ModificationId) -> CallId;
    /// Asks for an analysis of a source for the content types the factory lists.
    fn begin_request_analysis(&mut self, source: SourceId) -> CallId;
    /// Ends the document: access off, the graph destroyed, the plug-in's controller destroyed.
    /// Instances bound to it must be gone first.
    fn begin_close(&mut self) -> CallId;
    /// The answer of a call: none while it is out, then the result, once.
    fn poll_call(&mut self, id: CallId) -> Option<Result<AraAnswer, AraError>>;
    /// What the plug-in reported since the last poll. A document in this process also lets the
    /// plug-in report (`notifyModelUpdates`) here.
    fn poll(&mut self) -> Vec<AraEvent>;

    /// True once the plug-in's process is gone: every call fails, the document is not coming
    /// back (the owner makes a new one and restores the last archive).
    fn is_lost(&self) -> bool;
    /// Why the process is gone, once it is.
    fn lost_reason(&self) -> Option<String>;
    /// The call the plug-in has not answered although its process lives: it is NOT RESPONDING
    /// and answers again by itself when the late answer arrives. Always none in this process.
    fn not_responding(&self) -> Option<String>;
}

/// The document of a plug-in in this process: a [`DocumentController`] behind the seam.
pub struct LocalAraDocument {
    controller: DocumentController,
    info: AraInfo,
    answers: BTreeMap<CallId, Result<AraAnswer, AraError>>,
    next: u64,
}

impl LocalAraDocument {
    /// Opens the plug-in's factory the backend found and makes a document on the calling thread,
    /// which becomes the document's model thread.
    ///
    /// # Errors
    /// The factory cannot be used or the plug-in refuses to make a document (see
    /// [`AraHost::open`] and [`AraHost::create_document`]).
    pub fn open(
        handle: AraFactoryHandle,
        name: &str,
        rate: u32,
        opener: Arc<dyn SourceOpener>,
    ) -> Result<Self, AraError> {
        let info = handle.info().clone();
        let host = AraHost::open_handle(handle)?;
        let controller = host.create_document(DocumentConfig {
            name: name.to_string(),
            rate,
            opener,
        })?;
        Ok(Self {
            controller,
            info,
            answers: BTreeMap::new(),
            next: 1,
        })
    }

    /// The controller, for the code that binds instances to it (`bind_guard`) and for what the
    /// seam does not carry.
    pub fn controller(&mut self) -> &mut DocumentController {
        &mut self.controller
    }

    fn answer(&mut self, result: Result<AraAnswer, AraError>) -> CallId {
        let id = CallId(self.next);
        self.next += 1;
        self.answers.insert(id, result);
        id
    }
}

impl AraDocument for LocalAraDocument {
    fn info(&self) -> &AraInfo {
        &self.info
    }

    fn id(&self) -> AraDocumentId {
        self.controller.id()
    }

    fn generation(&self) -> u32 {
        self.controller.generation()
    }

    fn graph(&self) -> &GraphSpec {
        self.controller.graph()
    }

    fn region_handle(&self, region: RegionId) -> Option<AraRegionRef> {
        self.controller.region_handle(region)
    }

    fn sequence_handle(&self, sequence: SequenceId) -> Option<AraSequenceRef> {
        self.controller.sequence_handle(sequence)
    }

    fn begin_apply(&mut self, ops: Vec<GraphOp>) -> CallId {
        let result = self.controller.apply(&ops).map(AraAnswer::Applied);
        self.answer(result)
    }

    fn begin_set_access(&mut self, source: SourceId, on: bool) -> CallId {
        let result = self
            .controller
            .set_access(source, on)
            .map(|()| AraAnswer::Done);
        self.answer(result)
    }

    fn begin_store(&mut self) -> CallId {
        let result = self.controller.store().map(AraAnswer::Archive);
        self.answer(result)
    }

    fn begin_restore(&mut self, ops: Vec<GraphOp>, archive: Vec<u8>, archive_id: String) -> CallId {
        let result = self
            .controller
            .restore(&ops, &archive, &archive_id)
            .map(AraAnswer::Applied);
        self.answer(result)
    }

    fn begin_preserving(&mut self, modification: ModificationId) -> CallId {
        let result = self
            .controller
            .preserving(modification)
            .map(AraAnswer::Preserving);
        self.answer(result)
    }

    fn begin_request_analysis(&mut self, source: SourceId) -> CallId {
        let result = self
            .controller
            .request_analysis(source)
            .map(|()| AraAnswer::Done);
        self.answer(result)
    }

    fn begin_close(&mut self) -> CallId {
        let result = self.controller.destroy().map(|()| AraAnswer::Done);
        self.answer(result)
    }

    fn poll_call(&mut self, id: CallId) -> Option<Result<AraAnswer, AraError>> {
        self.answers.remove(&id)
    }

    fn poll(&mut self) -> Vec<AraEvent> {
        match self.controller.poll() {
            Ok(events) => events,
            Err(e) => vec![AraEvent::Log(e.to_string())],
        }
    }

    fn is_lost(&self) -> bool {
        false
    }

    fn lost_reason(&self) -> Option<String> {
        None
    }

    fn not_responding(&self) -> Option<String> {
        None
    }
}
