//! [`RemoteAraDocument`]: the parent's half of an ARA document that lives in a child process.
//!
//! It implements the same [`AraDocument`] seam as the in-process document, over the slot-0
//! messages of an ARA group child (see `atomik_plugin_ipc::group`). Every call is *begin and
//! poll*: the request goes out at once and the answer comes with a later poll; nothing here ever
//! waits for the child except [`PendingAraDocument::wait`], which is for callers that cannot
//! poll.
//!
//! * **Order.** The reader thread of the group puts what the child said into one queue, in the
//!   order it came. A change the plugin reported is therefore always taken before the answer of
//!   the call that caused it, and [`AraDocument::poll_call`] holds an answer back until
//!   [`AraDocument::poll`] has handed out the events that came before it.
//! * **Graph.** The document keeps the graph the child holds: the edits are checked on the pure
//!   twin of the plugin before they are sent (nothing oversized or invalid leaves the process),
//!   and the graph follows an answer, not a request. Only one edit cycle is out at a time.
//! * **Crash.** When the child's process ends, every call that is out and every later call fails
//!   with [`AraError::Lost`], [`AraDocument::is_lost`] is true and the reason is the process's
//!   own: the owner makes a new document (a new child) and restores the last archive it kept.
//! * **Hang.** A call the child has not answered within the call timeout while its process lives
//!   makes the document NOT RESPONDING ([`AraDocument::not_responding`]): calls still go out
//!   and queue behind the stuck one in the plugin, the process is not stopped, and the state
//!   clears by itself when the late answer arrives (decision: a silent plugin is never stopped by
//!   a timeout).

use crate::clock::now;
use crate::group::{Hub, Incoming};
use atomik_plugin_ara::{
    ApplyOutcome, AraAnswer, AraDocument, AraError, AraEvent, CallId, GraphOp, GraphSpec,
    ModificationId, RegionId, SequenceId, SourceId, apply_ops,
};
use atomik_plugin_host::{
    AraDocumentId, AraInfo, AraRegionRef, AraSequenceRef, forget_ara_controller,
};
use atomik_plugin_ipc::ara::{
    BlobAssembler, MAX_ARA_ARCHIVE, ara_error_of, check_ops, check_text, part_count, parts_of,
};
use atomik_plugin_ipc::{FromGroup, ToGroup, to_group_frame};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// What a call that is out is waiting for.
enum Pending {
    /// An edit cycle: the edits, which the graph takes when it is answered.
    Apply(Vec<GraphOp>),
    /// A restore: the same.
    Restore(Vec<GraphOp>),
    /// Anything else: nothing to do with the answer.
    Plain,
    /// The archive of a store is arriving.
    Archive(Option<BlobAssembler>),
}

struct Out {
    what: &'static str,
    since: Instant,
    pending: Pending,
}

/// An answer that is in, and how many events came before it.
struct Ready {
    answer: Result<AraAnswer, AraError>,
    after_events: u64,
}

/// A document that is being opened: the child was started and `AraOpen` is out. Poll it with
/// [`PendingAraDocument::poll`] or, when the caller cannot poll, [`PendingAraDocument::wait`].
pub struct PendingAraDocument {
    hub: Arc<Hub>,
    id: AraDocumentId,
    since: Instant,
    timeout: Duration,
    call_timeout: Duration,
    request: u64,
    done: bool,
}

impl PendingAraDocument {
    pub(crate) fn new(
        hub: Arc<Hub>,
        id: AraDocumentId,
        request: u64,
        timeout: Duration,
        call_timeout: Duration,
    ) -> Self {
        Self {
            hub,
            id,
            since: now(),
            timeout,
            call_timeout,
            request,
            done: false,
        }
    }

    /// Takes the answer of `AraOpen` if it came: the document, or why it could not be opened.
    pub fn poll(&mut self) -> Option<Result<RemoteAraDocument, AraError>> {
        if self.done {
            return None;
        }
        let (items, _) = self.hub.take_ara();
        let mut stash = Vec::new();
        let mut result = None;
        for item in items {
            match item {
                Incoming::Reply(reply) => match reply.0 {
                    FromGroup::AraOpened {
                        id,
                        info,
                        generation,
                    } if id == self.request => {
                        result = Some(Ok((info, generation)));
                    }
                    FromGroup::AraErr { id, kind, at, text } if id == self.request => {
                        result = Some(Err(ara_error_of(kind, at, text)));
                    }
                    _ => {}
                },
                note @ Incoming::Note(_) => stash.push(note),
            }
        }
        match result {
            Some(Ok((info, generation))) => {
                self.done = true;
                Some(Ok(RemoteAraDocument::new(
                    Arc::clone(&self.hub),
                    self.id,
                    info,
                    generation,
                    self.call_timeout,
                    stash,
                )))
            }
            Some(Err(e)) => {
                self.done = true;
                Some(Err(e))
            }
            None => {
                if let Some(reason) = self.hub.lost_reason() {
                    self.done = true;
                    return Some(Err(AraError::Refused(format!(
                        "the ARA plug-in's process ended while it opened the document: {reason}"
                    ))));
                }
                if now().saturating_duration_since(self.since) >= self.timeout {
                    self.done = true;
                    return Some(Err(AraError::Refused(
                        "the ARA plug-in did not open its document in time".to_string(),
                    )));
                }
                None
            }
        }
    }

    /// Waits for the answer (sleeping a millisecond between looks), up to the load timeout.
    ///
    /// # Errors
    /// Why the document could not be opened.
    pub fn wait(mut self) -> Result<RemoteAraDocument, AraError> {
        loop {
            if let Some(result) = self.poll() {
                return result;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

/// An ARA document in a child process. See the module docs.
pub struct RemoteAraDocument {
    hub: Arc<Hub>,
    id: AraDocumentId,
    info: AraInfo,
    generation: u32,
    /// The graph the child holds, as the answers made it.
    graph: GraphSpec,
    /// How long a call may be unanswered before the document is NOT RESPONDING.
    quiet: Duration,
    next: u64,
    out: BTreeMap<u64, Out>,
    ready: BTreeMap<u64, Ready>,
    /// Events that came and have not been handed out.
    events: Vec<AraEvent>,
    /// How many events came, and how many were handed out.
    received: u64,
    seen: u64,
    lost: Option<String>,
    /// A request that was never sent (it was refused or the child was gone) waits here for its
    /// answer: it fails at the next poll like any other.
    refused: BTreeMap<u64, AraError>,
}

impl RemoteAraDocument {
    fn new(
        hub: Arc<Hub>,
        id: AraDocumentId,
        info: AraInfo,
        generation: u32,
        quiet: Duration,
        early: Vec<Incoming>,
    ) -> Self {
        let mut doc = Self {
            hub,
            id,
            info,
            generation,
            graph: GraphSpec::default(),
            quiet,
            next: 1,
            out: BTreeMap::new(),
            ready: BTreeMap::new(),
            events: Vec::new(),
            received: 0,
            seen: 0,
            lost: None,
            refused: BTreeMap::new(),
        };
        for item in early {
            doc.take(item);
        }
        doc
    }

    /// Ends the plug-in's process now: the owner gives up on a document that is NOT RESPONDING
    /// (or the user stops it). The document becomes lost at the next poll; the instances in the
    /// process are lost with it.
    pub fn stop_process(&self) {
        self.hub.kill();
    }

    /// Takes what arrived and says how many events and answers wait (tests).
    #[cfg(test)]
    pub(crate) fn arrived(&mut self) -> (usize, usize) {
        self.pump();
        (self.events.len(), self.ready.len() + self.refused.len())
    }

    /// Notices a process that ended: every call that is out fails with the reason.
    fn check_lost(&mut self) {
        if self.lost.is_none()
            && let Some(reason) = self.hub.lost_reason()
        {
            self.lost = Some(reason);
        }
        if let Some(reason) = self.lost.clone() {
            let calls: Vec<u64> = self.out.keys().copied().collect();
            for call in calls {
                self.out.remove(&call);
                self.finish(call, Err(AraError::Lost(reason.clone())));
            }
        }
    }

    fn finish(&mut self, call: u64, answer: Result<AraAnswer, AraError>) {
        self.ready.insert(
            call,
            Ready {
                answer,
                after_events: self.received,
            },
        );
    }

    /// Takes what the child said, in order, and notices a process that ended.
    fn pump(&mut self) {
        let (items, dropped) = self.hub.take_ara();
        if dropped > 0 {
            self.events.push(AraEvent::Log(format!(
                "{dropped} notes of the ARA plug-in were dropped: nobody polled the document"
            )));
            self.received += 1;
        }
        for item in items {
            self.take(item);
        }
        self.check_lost();
    }

    fn take(&mut self, item: Incoming) {
        match item {
            Incoming::Note(event) => {
                self.events.push(event);
                self.received += 1;
            }
            Incoming::Reply(reply) => self.reply(reply.0, reply.1),
        }
    }

    fn reply(&mut self, msg: FromGroup, blob: Option<Vec<u8>>) {
        match msg {
            FromGroup::AraOk { id } => self.complete(id, Ok(AraAnswer::Done)),
            FromGroup::AraApplied { id, access_off } => {
                let answer = match self.out.get(&id).map(|o| &o.pending) {
                    Some(Pending::Apply(ops) | Pending::Restore(ops)) => {
                        match apply_ops(&self.graph, ops) {
                            Ok(graph) => {
                                self.graph = graph;
                                Ok(AraAnswer::Applied(ApplyOutcome {
                                    access_off: access_off.into_iter().map(SourceId).collect(),
                                }))
                            }
                            Err(e) => Err(AraError::Graph(e)),
                        }
                    }
                    _ => Err(AraError::Invalid(
                        "the child answered an edit cycle nobody asked for".to_string(),
                    )),
                };
                self.complete(id, answer);
            }
            FromGroup::AraPreserving { id, value } => {
                self.complete(id, Ok(AraAnswer::Preserving(value)));
            }
            FromGroup::AraArchive { id, bytes, parts } => {
                let result = match BlobAssembler::new(bytes, parts) {
                    Ok(mut assembler) => assembler
                        .push(0, &blob.unwrap_or_default())
                        .map(|()| assembler),
                    Err(text) => Err(text),
                };
                match result {
                    Ok(assembler) => self.archive_part(id, assembler),
                    Err(text) => self.complete(id, Err(AraError::Invalid(text))),
                }
            }
            FromGroup::AraBlobPart { id, index } => {
                let taken = match self.out.get_mut(&id) {
                    Some(Out {
                        pending: Pending::Archive(slot),
                        ..
                    }) => slot.take(),
                    _ => None,
                };
                if let Some(mut assembler) = taken {
                    match assembler.push(index, &blob.unwrap_or_default()) {
                        Ok(()) => self.archive_part(id, assembler),
                        Err(text) => self.complete(id, Err(AraError::Invalid(text))),
                    }
                }
            }
            FromGroup::AraErr { id, kind, at, text } => {
                self.complete(id, Err(ara_error_of(kind, at, text)));
            }
            // Not an answer of an open document.
            FromGroup::AraOpened { .. }
            | FromGroup::AraNote { .. }
            | FromGroup::AttachFailed { .. }
            | FromGroup::Detached { .. } => {}
        }
    }

    /// Puts the archive back in its call when it is not whole yet, or answers when it is.
    fn archive_part(&mut self, id: u64, assembler: BlobAssembler) {
        if assembler.is_complete() {
            let answer = assembler
                .finish()
                .map(AraAnswer::Archive)
                .map_err(AraError::Invalid);
            self.complete(id, answer);
        } else if let Some(Out { pending, .. }) = self.out.get_mut(&id) {
            *pending = Pending::Archive(Some(assembler));
        }
    }

    fn complete(&mut self, id: u64, answer: Result<AraAnswer, AraError>) {
        if self.out.remove(&id).is_some() {
            self.finish(id, answer);
        }
    }

    /// Begins a call: the frames go out in order, or the call fails at the next poll.
    fn send(
        &mut self,
        what: &'static str,
        pending: Pending,
        build: impl FnOnce(u64) -> Vec<(ToGroup, Option<Vec<u8>>)>,
    ) -> CallId {
        let call = self.next;
        self.next += 1;
        self.pump();
        if let Some(reason) = self.lost.clone() {
            self.refused.insert(call, AraError::Lost(reason));
            return CallId(call);
        }
        let mut frames = Vec::new();
        for (msg, blob) in build(call) {
            match to_group_frame(&msg, blob.as_deref()) {
                Ok(frame) => frames.push(frame),
                Err(e) => {
                    self.refused.insert(
                        call,
                        AraError::Invalid(format!("{what} is too large to send: {e}")),
                    );
                    return CallId(call);
                }
            }
        }
        for frame in frames {
            if !self.hub.send_frame(frame) {
                self.check_lost();
                let reason = self
                    .lost
                    .clone()
                    .unwrap_or_else(|| "the channel to the plug-in's process is closed".into());
                self.refused.insert(call, AraError::Lost(reason));
                return CallId(call);
            }
        }
        self.out.insert(
            call,
            Out {
                what,
                since: now(),
                pending,
            },
        );
        CallId(call)
    }

    /// A call that fails because the process is gone, when it is: that is the news, whatever else
    /// is wrong with the request.
    fn refuse_if_lost(&mut self) -> Option<CallId> {
        self.pump();
        let reason = self.lost.clone()?;
        let call = self.next;
        self.next += 1;
        self.refused.insert(call, AraError::Lost(reason));
        Some(CallId(call))
    }

    fn refuse(&mut self, text: &str) -> CallId {
        let call = self.next;
        self.next += 1;
        self.refused
            .insert(call, AraError::Invalid(text.to_string()));
        CallId(call)
    }

    /// True while an edit cycle, a restore or a store is out: another of them would overlap.
    fn cycle_out(&self) -> bool {
        self.out.values().any(|o| {
            matches!(
                o.pending,
                Pending::Apply(_) | Pending::Restore(_) | Pending::Archive(_)
            )
        })
    }
}

impl AraDocument for RemoteAraDocument {
    fn info(&self) -> &AraInfo {
        &self.info
    }

    fn id(&self) -> AraDocumentId {
        self.id
    }

    fn generation(&self) -> u32 {
        self.generation
    }

    fn graph(&self) -> &GraphSpec {
        &self.graph
    }

    fn region_handle(&self, region: RegionId) -> Option<AraRegionRef> {
        // The child knows the region by the id the parent made it with: the handle carries it.
        let id = usize::try_from(region.0).ok()?;
        self.graph
            .regions
            .contains_key(&region)
            .then_some(AraRegionRef(id))
    }

    fn sequence_handle(&self, sequence: SequenceId) -> Option<AraSequenceRef> {
        // As for a region: the child knows the sequence by the id the parent made it with.
        let id = usize::try_from(sequence.0).ok()?;
        self.graph
            .sequences
            .contains_key(&sequence)
            .then_some(AraSequenceRef(id))
    }

    fn begin_apply(&mut self, ops: Vec<GraphOp>) -> CallId {
        if let Some(call) = self.refuse_if_lost() {
            return call;
        }
        if self.cycle_out() {
            return self.refuse("an edit cycle, a restore or a store is still out");
        }
        if let Err(text) = check_ops(&ops) {
            return self.refuse(&text);
        }
        if let Err(e) = apply_ops(&self.graph, &ops) {
            let call = self.next;
            self.next += 1;
            self.refused.insert(call, AraError::Graph(e));
            return CallId(call);
        }
        if ops.is_empty() {
            let call = self.next;
            self.next += 1;
            self.finish(call, Ok(AraAnswer::Applied(ApplyOutcome::default())));
            return CallId(call);
        }
        let sent = ops.clone();
        self.send("AraApply", Pending::Apply(ops), move |id| {
            vec![(ToGroup::AraApply { id, ops: sent }, None)]
        })
    }

    fn begin_set_access(&mut self, source: SourceId, on: bool) -> CallId {
        if self.cycle_out() {
            return self.refuse("an edit cycle, a restore or a store is still out");
        }
        self.send("AraSetAccess", Pending::Plain, move |id| {
            vec![(
                ToGroup::AraSetAccess {
                    id,
                    source: source.0,
                    on,
                },
                None,
            )]
        })
    }

    fn begin_store(&mut self) -> CallId {
        if self.cycle_out() {
            return self.refuse("an edit cycle, a restore or a store is still out");
        }
        self.send("AraStore", Pending::Archive(None), |id| {
            vec![(ToGroup::AraStore { id }, None)]
        })
    }

    fn begin_restore(&mut self, ops: Vec<GraphOp>, archive: Vec<u8>, archive_id: String) -> CallId {
        if self.cycle_out() {
            return self.refuse("an edit cycle, a restore or a store is still out");
        }
        if archive.len() > MAX_ARA_ARCHIVE {
            return self.refuse(&format!(
                "an archive of {} bytes is over the limit of {MAX_ARA_ARCHIVE}",
                archive.len()
            ));
        }
        if let Err(text) = check_ops(&ops).and_then(|()| check_text("an archive id", &archive_id)) {
            return self.refuse(&text);
        }
        if let Err(e) = apply_ops(&self.graph, &ops) {
            let call = self.next;
            self.next += 1;
            self.refused.insert(call, AraError::Graph(e));
            return CallId(call);
        }
        let sent = ops.clone();
        self.send("AraRestore", Pending::Restore(ops), move |id| {
            let bytes = archive.len() as u64;
            let parts = part_count(archive.len());
            let mut frames = Vec::new();
            for (i, part) in parts_of(&archive).enumerate() {
                let part = Some(part.to_vec());
                if i == 0 {
                    frames.push((
                        ToGroup::AraRestore {
                            id,
                            ops: sent.clone(),
                            archive_id: archive_id.clone(),
                            bytes,
                            parts,
                        },
                        part,
                    ));
                } else {
                    frames.push((
                        ToGroup::AraBlobPart {
                            id,
                            index: u32::try_from(i).unwrap_or(u32::MAX),
                        },
                        part,
                    ));
                }
            }
            frames
        })
    }

    fn begin_preserving(&mut self, modification: ModificationId) -> CallId {
        self.send("AraPreserving", Pending::Plain, move |id| {
            vec![(
                ToGroup::AraPreserving {
                    id,
                    modification: modification.0,
                },
                None,
            )]
        })
    }

    fn begin_request_analysis(&mut self, source: SourceId) -> CallId {
        self.send("AraRequestAnalysis", Pending::Plain, move |id| {
            vec![(
                ToGroup::AraRequestAnalysis {
                    id,
                    source: source.0,
                },
                None,
            )]
        })
    }

    fn begin_close(&mut self) -> CallId {
        self.send("AraClose", Pending::Plain, |id| {
            vec![(ToGroup::AraClose { id }, None)]
        })
    }

    fn poll_call(&mut self, id: CallId) -> Option<Result<AraAnswer, AraError>> {
        self.pump();
        if let Some(e) = self.refused.remove(&id.0) {
            return Some(Err(e));
        }
        // An answer waits until the events that came before it were handed out.
        if self
            .ready
            .get(&id.0)
            .is_some_and(|r| r.after_events > self.seen)
        {
            return None;
        }
        self.ready.remove(&id.0).map(|r| r.answer)
    }

    fn poll(&mut self) -> Vec<AraEvent> {
        self.pump();
        let events = std::mem::take(&mut self.events);
        self.seen += events.len() as u64;
        events
    }

    fn is_lost(&self) -> bool {
        self.lost.is_some() || !self.hub.alive()
    }

    fn lost_reason(&self) -> Option<String> {
        self.lost.clone().or_else(|| self.hub.lost_reason())
    }

    fn not_responding(&self) -> Option<String> {
        if self.is_lost() {
            return None;
        }
        let at = now();
        self.out
            .values()
            .filter(|o| at.saturating_duration_since(o.since) >= self.quiet)
            .min_by_key(|o| o.since)
            .map(|o| format!("{} is not answered", o.what))
    }
}

impl Drop for RemoteAraDocument {
    fn drop(&mut self) {
        forget_ara_controller(self.id);
        // Best effort: the child ends when its last instance leaves and the group closes, but it
        // may also destroy the document first.
        let call = self.next;
        let msg = ToGroup::AraClose { id: call };
        if let Ok(frame) = to_group_frame(&msg, None) {
            let _ = self.hub.send_frame(frame);
        }
    }
}
