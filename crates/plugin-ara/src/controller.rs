//! The document controller: one ARA document of one plug-in, driven from the model thread.
//!
//! A [`DocumentController`] owns the plug-in's document controller and the host side of it (the
//! shared state the interface tables read). It is created on the model thread and every call
//! on it, and the creation and destruction of the instances bound to it, happen on that thread:
//! the type is neither `Send` nor `Sync`.
//!
//! # Life cycle
//!
//! * [`crate::AraHost::create_document`] creates it and registers it with the plugin seam
//!   ([`atomik_plugin_host::register_ara_controller`]) under [`DocumentController::id`], which is
//!   what an instance's `AraBinding` names. An instance bound to it is held by a
//!   [`BindGuard`]; the document refuses to be destroyed while one is alive, so the controller
//!   always outlives every bound instance.
//! * [`DocumentController::apply`] sends a list of [`GraphOp`]s as one edit cycle
//!   (`beginEditing`, the edits, `endEditing`, then `notifyModelUpdates`, as a host that reads
//!   the plug-in's content should). The list is checked on the pure twin of the plug-in first, so
//!   an edit the interface would refuse sends nothing. A failure inside the cycle leaves the
//!   plug-in and the host disagreeing about the graph: the document is failed for good.
//! * Sample access is switched by [`DocumentController::set_access`], outside edit cycles, and
//!   only for the sources the caller says. `apply` switches it off by itself, first, for a source
//!   that is destroyed or deactivated or whose frame count, rate or channel count changes (the
//!   interface allows those only while access is off) and reports which ones, so the caller can
//!   switch the survivors on again.
//! * [`DocumentController::poll`] calls `notifyModelUpdates` and returns what the plug-in told
//!   the host meanwhile.
//! * [`DocumentController::store`] stores the whole document into bytes, and
//!   [`DocumentController::restore`] makes the graph and restores the plug-in's state from such
//!   bytes in one edit cycle, after checking the archive id against the plug-in's own and its
//!   list of older ones.
//! * [`DocumentController::destroy`] (or dropping the controller) switches access off, destroys
//!   the graph in one edit cycle and the plug-in's controller, and forgets the registration.
//!   Dropping a controller while an instance is bound deliberately leaks it: destroying the
//!   plug-in's controller under a live instance would be worse.

use crate::error::AraError;
use crate::events::AraEvent;
use crate::graph::{
    GraphOp, GraphSpec, ModificationId, RegionId, SequenceId, SourceId, apply_op, apply_ops,
    plan_teardown,
};
use crate::host::{AraHost, DocumentConfig, asserts_mark, asserts_since};
use crate::props::{
    ContextProps, DocumentProps, ModificationProps, RegionProps, SequenceProps, SourceProps,
    context_host_ref,
};
use crate::state::{ArchiveBuffer, HostState, MAX_ARCHIVE_BYTES};
use crate::tables;
use atomik_ara_api::*;
use atomik_plugin_host::{
    AraDocumentId, AraRegionRef, AraSequenceRef, forget_ara_controller, register_ara_controller,
};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, PoisonError};
use std::thread::ThreadId;

/// The function pointers of the plug-in's document controller table, copied by value.
#[derive(Clone, Copy)]
struct Fns {
    destroy: ara_fn!((ARADocumentControllerRef)),
    begin_editing: ara_fn!((ARADocumentControllerRef)),
    end_editing: ara_fn!((ARADocumentControllerRef)),
    notify_model_updates: ara_fn!((ARADocumentControllerRef)),
    update_document: ara_fn!((ARADocumentControllerRef, *const ARADocumentProperties)),
    create_context: ara_fn!((ARADocumentControllerRef, ARAMusicalContextHostRef, *const ARAMusicalContextProperties) -> ARAMusicalContextRef),
    update_context: ara_fn!((
        ARADocumentControllerRef,
        ARAMusicalContextRef,
        *const ARAMusicalContextProperties
    )),
    update_context_content: ara_fn!((
        ARADocumentControllerRef,
        ARAMusicalContextRef,
        *const ARAContentTimeRange,
        ARAContentUpdateFlags
    )),
    destroy_context: ara_fn!((ARADocumentControllerRef, ARAMusicalContextRef)),
    create_source: ara_fn!((ARADocumentControllerRef, ARAAudioSourceHostRef, *const ARAAudioSourceProperties) -> ARAAudioSourceRef),
    update_source: ara_fn!((
        ARADocumentControllerRef,
        ARAAudioSourceRef,
        *const ARAAudioSourceProperties
    )),
    update_source_content: ara_fn!((
        ARADocumentControllerRef,
        ARAAudioSourceRef,
        *const ARAContentTimeRange,
        ARAContentUpdateFlags
    )),
    enable_access: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARABool)),
    deactivate_source: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARABool)),
    destroy_source: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef)),
    create_modification: ara_fn!((ARADocumentControllerRef, ARAAudioSourceRef, ARAAudioModificationHostRef, *const ARAAudioModificationProperties) -> ARAAudioModificationRef),
    clone_modification: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAAudioModificationHostRef, *const ARAAudioModificationProperties) -> ARAAudioModificationRef),
    update_modification: ara_fn!((
        ARADocumentControllerRef,
        ARAAudioModificationRef,
        *const ARAAudioModificationProperties
    )),
    deactivate_modification: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARABool)),
    destroy_modification: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef)),
    create_region: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef, ARAPlaybackRegionHostRef, *const ARAPlaybackRegionProperties) -> ARAPlaybackRegionRef),
    update_region: ara_fn!((
        ARADocumentControllerRef,
        ARAPlaybackRegionRef,
        *const ARAPlaybackRegionProperties
    )),
    destroy_region: ara_fn!((ARADocumentControllerRef, ARAPlaybackRegionRef)),
    request_analysis: ara_fn!((
        ARADocumentControllerRef,
        ARAAudioSourceRef,
        ARASize,
        *const ARAContentType
    )),
    create_sequence: ara_fn!((ARADocumentControllerRef, ARARegionSequenceHostRef, *const ARARegionSequenceProperties) -> ARARegionSequenceRef),
    update_sequence: ara_fn!((
        ARADocumentControllerRef,
        ARARegionSequenceRef,
        *const ARARegionSequenceProperties
    )),
    destroy_sequence: ara_fn!((ARADocumentControllerRef, ARARegionSequenceRef)),
    store: ara_fn!((ARADocumentControllerRef, ARAArchiveWriterHostRef, *const ARAStoreObjectsFilter) -> ARABool),
    /// Optional: after the part of the table the host requires.
    restore: ara_fn!((ARADocumentControllerRef, ARAArchiveReaderHostRef, *const ARARestoreObjectsFilter) -> ARABool),
    /// Optional: after the part of the table the host requires.
    preserving: ara_fn!((ARADocumentControllerRef, ARAAudioModificationRef) -> ARABool),
}

/// The size a plug-in's table must reach: through `storeObjectsToArchive`.
const REQUIRED_TABLE_SIZE: usize =
    implemented_struct_size!(ARADocumentControllerInterface, storeObjectsToArchive);

/// Calls a function of the plug-in's table; the text says which function the plug-in lacks.
macro_rules! call {
    ($self:expr, $f:ident($($arg:expr),*)) => {
        match $self.fns.$f {
            // SAFETY: the plug-in's own table entry, called with references the plug-in gave and
            // pointers that live for the call, on the model thread, in an order and a state the
            // twin of the plug-in checked.
            Some(f) => Ok(unsafe { f($self.controller, $($arg),*) }),
            None => Err(format!("the plug-in has no {}", stringify!($f))),
        }
    };
}

/// The plug-in's objects by the caller's ids: the reference the plug-in gave and the host
/// reference token the plug-in was given for it.
#[derive(Default)]
struct Objects {
    context: Option<(ARAMusicalContextRef, usize)>,
    sequences: BTreeMap<SequenceId, (ARARegionSequenceRef, usize)>,
    sources: BTreeMap<SourceId, SourceObject>,
    modifications: BTreeMap<ModificationId, (ARAAudioModificationRef, usize)>,
    regions: BTreeMap<RegionId, (ARAPlaybackRegionRef, usize)>,
}

struct SourceObject {
    plugin: ARAAudioSourceRef,
    token: usize,
    entry: Arc<crate::state::SourceEntry>,
}

/// Held for each instance bound to a document: the document refuses to be destroyed while one
/// is alive. Drop it when the instance is gone (the instance is destroyed on the model thread
/// before its document).
#[derive(Debug)]
pub struct BindGuard {
    count: Arc<AtomicUsize>,
}

impl Drop for BindGuard {
    fn drop(&mut self) {
        self.count.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What an edit cycle did besides the edits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ApplyOutcome {
    /// Sources whose sample access was switched off before the cycle because the cycle destroys,
    /// deactivates or changes them; the caller switches it on again for those that live on.
    pub access_off: Vec<SourceId>,
}

/// One ARA document of one plug-in. See the module docs.
pub struct DocumentController {
    host: Rc<AraHost>,
    state: Arc<HostState>,
    thread: ThreadId,
    controller: ARADocumentControllerRef,
    fns: Fns,
    id: AraDocumentId,
    guards: Arc<AtomicUsize>,
    objects: Objects,
    graph: GraphSpec,
    rate: u32,
    failed: Option<String>,
    destroyed: bool,
    /// The host instance the plug-in was given; kept alive as long as the controller.
    host_instance: Option<Box<ARADocumentControllerHostInstance>>,
}

/// The names the table loader reads, once, so the list of members is in one place.
macro_rules! load {
    ($table:expr, $size:expr, $name:ident) => {
        if implements_field!($size, ARADocumentControllerInterface, $name) {
            // SAFETY: the table is the plug-in's, valid for reads of `structSize` bytes, which
            // reaches this member (checked); it is read by value.
            unsafe { read_member!($table, ARADocumentControllerInterface, $name) }
        } else {
            None
        }
    };
}

impl DocumentController {
    pub(crate) fn create(host: Rc<AraHost>, config: DocumentConfig) -> Result<Self, AraError> {
        if config.rate == 0 {
            return Err(AraError::Invalid(
                "a document has a sample rate".to_string(),
            ));
        }
        let state = Arc::new(HostState::new(config.opener));
        state.set_rate(config.rate);
        let state_ref = Arc::as_ptr(&state).cast_mut().cast::<c_void>();
        let instance = Box::new(ARADocumentControllerHostInstance {
            structSize: kARADocumentControllerHostInstanceMinSize,
            audioAccessControllerHostRef: ARAAudioAccessControllerHostRef(state_ref),
            audioAccessControllerInterface: &raw const tables::AUDIO,
            archivingControllerHostRef: ARAArchivingControllerHostRef(state_ref),
            archivingControllerInterface: &raw const tables::ARCHIVING,
            contentAccessControllerHostRef: ARAContentAccessControllerHostRef(state_ref),
            contentAccessControllerInterface: &raw const tables::CONTENT,
            modelUpdateControllerHostRef: ARAModelUpdateControllerHostRef(state_ref),
            modelUpdateControllerInterface: &raw const tables::MODEL_UPDATE,
            playbackControllerHostRef: ARAPlaybackControllerHostRef(state_ref),
            playbackControllerInterface: &raw const tables::PLAYBACK,
        });
        let props = DocumentProps::new(&config.name);
        // SAFETY: the factory is valid while the module is loaded (the caller of `AraHost::open`
        // promised); `create` is its own function, called with a host instance and properties
        // that live for the call.
        let block = unsafe {
            let create = read_member!(
                host.factory(),
                ARAFactory,
                createDocumentControllerWithDocument
            )
            .ok_or_else(|| AraError::Refused("the factory cannot create documents".to_string()))?;
            create(&raw const *instance, props.as_ptr())
        };
        if block.is_null() {
            return Err(AraError::Refused(
                "the plug-in refused to create a document controller".to_string(),
            ));
        }
        // SAFETY: a non-null block is the plug-in's, valid for reads of its `structSize`.
        let (controller, table) = unsafe {
            let size = read_member!(block, ARADocumentControllerInstance, structSize);
            if size < kARADocumentControllerInstanceMinSize {
                return Err(AraError::Refused(
                    "the document controller instance is shorter than its first version"
                        .to_string(),
                ));
            }
            (
                read_member!(block, ARADocumentControllerInstance, documentControllerRef),
                read_member!(
                    block,
                    ARADocumentControllerInstance,
                    documentControllerInterface
                ),
            )
        };
        if controller.is_null() || table.is_null() {
            return Err(AraError::Refused(
                "the plug-in gave no document controller".to_string(),
            ));
        }
        // SAFETY: the table is the plug-in's, valid for reads of its `structSize`.
        let size = unsafe { read_member!(table, ARADocumentControllerInterface, structSize) };
        // From here a failure destroys the controller the plug-in made.
        let refuse = |text: String| {
            if size >= kARADocumentControllerInterfaceMinSize {
                // SAFETY: `destroyDocumentController` is within the first version of the table,
                // which the size reaches; the controller is the one the plug-in just gave.
                unsafe {
                    if let Some(destroy) = read_member!(
                        table,
                        ARADocumentControllerInterface,
                        destroyDocumentController
                    ) {
                        destroy(controller);
                    }
                }
            }
            AraError::Refused(text)
        };
        if size < REQUIRED_TABLE_SIZE {
            return Err(refuse(format!(
                "the document controller table is {size} bytes, the host needs {REQUIRED_TABLE_SIZE} \
                 (it must reach storeObjectsToArchive)"
            )));
        }
        let fns = Fns {
            destroy: load!(table, size, destroyDocumentController),
            begin_editing: load!(table, size, beginEditing),
            end_editing: load!(table, size, endEditing),
            notify_model_updates: load!(table, size, notifyModelUpdates),
            update_document: load!(table, size, updateDocumentProperties),
            create_context: load!(table, size, createMusicalContext),
            update_context: load!(table, size, updateMusicalContextProperties),
            update_context_content: load!(table, size, updateMusicalContextContent),
            destroy_context: load!(table, size, destroyMusicalContext),
            create_source: load!(table, size, createAudioSource),
            update_source: load!(table, size, updateAudioSourceProperties),
            update_source_content: load!(table, size, updateAudioSourceContent),
            enable_access: load!(table, size, enableAudioSourceSamplesAccess),
            deactivate_source: load!(table, size, deactivateAudioSourceForUndoHistory),
            destroy_source: load!(table, size, destroyAudioSource),
            create_modification: load!(table, size, createAudioModification),
            clone_modification: load!(table, size, cloneAudioModification),
            update_modification: load!(table, size, updateAudioModificationProperties),
            deactivate_modification: load!(table, size, deactivateAudioModificationForUndoHistory),
            destroy_modification: load!(table, size, destroyAudioModification),
            create_region: load!(table, size, createPlaybackRegion),
            update_region: load!(table, size, updatePlaybackRegionProperties),
            destroy_region: load!(table, size, destroyPlaybackRegion),
            request_analysis: load!(table, size, requestAudioSourceContentAnalysis),
            create_sequence: load!(table, size, createRegionSequence),
            update_sequence: load!(table, size, updateRegionSequenceProperties),
            destroy_sequence: load!(table, size, destroyRegionSequence),
            store: load!(table, size, storeObjectsToArchive),
            restore: load!(table, size, restoreObjectsFromArchive),
            preserving: load!(table, size, isAudioModificationPreservingAudioSourceSignal),
        };
        let missing = [
            (fns.destroy.is_none(), "destroyDocumentController"),
            (fns.begin_editing.is_none(), "beginEditing"),
            (fns.end_editing.is_none(), "endEditing"),
            (fns.notify_model_updates.is_none(), "notifyModelUpdates"),
            (fns.update_document.is_none(), "updateDocumentProperties"),
            (fns.create_context.is_none(), "createMusicalContext"),
            (
                fns.update_context.is_none(),
                "updateMusicalContextProperties",
            ),
            (
                fns.update_context_content.is_none(),
                "updateMusicalContextContent",
            ),
            (fns.destroy_context.is_none(), "destroyMusicalContext"),
            (fns.create_source.is_none(), "createAudioSource"),
            (fns.update_source.is_none(), "updateAudioSourceProperties"),
            (
                fns.update_source_content.is_none(),
                "updateAudioSourceContent",
            ),
            (
                fns.enable_access.is_none(),
                "enableAudioSourceSamplesAccess",
            ),
            (
                fns.deactivate_source.is_none(),
                "deactivateAudioSourceForUndoHistory",
            ),
            (fns.destroy_source.is_none(), "destroyAudioSource"),
            (fns.create_modification.is_none(), "createAudioModification"),
            (fns.clone_modification.is_none(), "cloneAudioModification"),
            (
                fns.update_modification.is_none(),
                "updateAudioModificationProperties",
            ),
            (
                fns.deactivate_modification.is_none(),
                "deactivateAudioModificationForUndoHistory",
            ),
            (
                fns.destroy_modification.is_none(),
                "destroyAudioModification",
            ),
            (fns.create_region.is_none(), "createPlaybackRegion"),
            (
                fns.update_region.is_none(),
                "updatePlaybackRegionProperties",
            ),
            (fns.destroy_region.is_none(), "destroyPlaybackRegion"),
            (
                fns.request_analysis.is_none(),
                "requestAudioSourceContentAnalysis",
            ),
            (fns.create_sequence.is_none(), "createRegionSequence"),
            (
                fns.update_sequence.is_none(),
                "updateRegionSequenceProperties",
            ),
            (fns.destroy_sequence.is_none(), "destroyRegionSequence"),
            (fns.store.is_none(), "storeObjectsToArchive"),
        ]
        .into_iter()
        .find(|(absent, _)| *absent);
        if let Some((_, name)) = missing {
            return Err(refuse(format!("the document controller has no {name}")));
        }
        let id = register_ara_controller(controller.0 as usize);
        Ok(Self {
            host,
            state,
            thread: std::thread::current().id(),
            controller,
            fns,
            id,
            guards: Arc::new(AtomicUsize::new(0)),
            objects: Objects::default(),
            graph: GraphSpec {
                name: config.name,
                ..GraphSpec::default()
            },
            rate: config.rate,
            failed: None,
            destroyed: false,
            host_instance: Some(instance),
        })
    }

    // ----- what the document is ------------------------------------------------------------------

    /// The id an instance's `AraBinding` names this document with.
    pub fn id(&self) -> AraDocumentId {
        self.id
    }

    /// The API generation agreed with the plug-in.
    pub fn generation(&self) -> u32 {
        self.host.generation()
    }

    /// The plug-in's host.
    pub fn host(&self) -> &Rc<AraHost> {
        &self.host
    }

    /// The graph the plug-in holds: what the edits applied so far made.
    pub fn graph(&self) -> &GraphSpec {
        &self.graph
    }

    /// Why the document is unusable, when an edit cycle failed.
    pub fn failure(&self) -> Option<&str> {
        self.failed.as_deref()
    }

    /// Takes a guard for an instance about to be bound: hold it as long as the instance lives.
    pub fn bind_guard(&self) -> BindGuard {
        self.guards.fetch_add(1, Ordering::SeqCst);
        BindGuard {
            count: Arc::clone(&self.guards),
        }
    }

    /// How many bound instances are alive.
    pub fn bound_instances(&self) -> usize {
        self.guards.load(Ordering::SeqCst)
    }

    /// How many readers the plug-in holds open.
    pub fn open_readers(&self) -> usize {
        self.state.open_readers()
    }

    /// True while the plug-in may read the source's samples.
    pub fn access(&self, source: SourceId) -> bool {
        self.objects
            .sources
            .get(&source)
            .is_some_and(|s| s.entry.access.load(Ordering::Acquire))
    }

    /// The plug-in's reference of a region, for the renderers that are told what to render.
    pub fn region_ref(&self, region: RegionId) -> Option<ARAPlaybackRegionRef> {
        self.objects.regions.get(&region).map(|r| r.0)
    }

    /// The handle of a region for the plugin seam: what
    /// [`atomik_plugin_host::PluginInstance::ara_set_playback_regions`] takes to tell a bound
    /// renderer which regions to render.
    pub fn region_handle(&self, region: RegionId) -> Option<AraRegionRef> {
        self.region_ref(region).map(|r| AraRegionRef(r.0 as usize))
    }

    /// The plug-in's reference of a region sequence, for the editor renderer and the selection.
    pub fn sequence_ref(&self, sequence: SequenceId) -> Option<ARARegionSequenceRef> {
        self.objects.sequences.get(&sequence).map(|r| r.0)
    }

    /// The handle of a region sequence for the plugin seam: what
    /// [`atomik_plugin_host::PluginInstance::ara_set_editor_scope`] and `ara_select` take to
    /// name a track to a bound editor.
    pub fn sequence_handle(&self, sequence: SequenceId) -> Option<AraSequenceRef> {
        self.sequence_ref(sequence)
            .map(|r| AraSequenceRef(r.0 as usize))
    }
    /// The plug-in's reference of an audio modification.
    pub fn modification_ref(
        &self,
        modification: ModificationId,
    ) -> Option<ARAAudioModificationRef> {
        self.objects.modifications.get(&modification).map(|r| r.0)
    }

    /// The plug-in's own reference of its document controller, for a test that looks into a
    /// plug-in linked into the test binary.
    #[doc(hidden)]
    pub fn controller_ref(&self) -> ARADocumentControllerRef {
        self.controller
    }

    /// The tables the plug-in was given, for a test that stands in for the plug-in and calls the
    /// host's functions itself. Valid while the controller lives.
    #[doc(hidden)]
    pub fn host_instance(&self) -> *const ARADocumentControllerHostInstance {
        self.host_instance
            .as_deref()
            .map_or(std::ptr::null(), std::ptr::from_ref)
    }

    /// The host reference the plug-in was given for a source: the value a plug-in passes to the
    /// audio access table. For a test that stands in for the plug-in.
    #[doc(hidden)]
    pub fn source_host_ref(&self, source: SourceId) -> Option<ARAAudioSourceHostRef> {
        self.objects
            .sources
            .get(&source)
            .map(|s| ARAAudioSourceHostRef(s.token as *mut c_void))
    }

    fn usable(&self) -> Result<(), AraError> {
        if self.destroyed {
            return Err(AraError::Invalid("the document is destroyed".to_string()));
        }
        if std::thread::current().id() != self.thread {
            return Err(AraError::Invalid(
                "an ARA document is used on the thread that made it".to_string(),
            ));
        }
        match &self.failed {
            Some(text) => Err(AraError::Failed(text.clone())),
            None => Ok(()),
        }
    }

    // ----- edit cycles ---------------------------------------------------------------------------

    /// Sends `ops` as one edit cycle. Nothing is sent when the twin of the plug-in refuses the
    /// list; a failure of the plug-in inside the cycle ends the cycle and fails the document.
    ///
    /// # Errors
    /// [`AraError::Graph`] for a list the interface would refuse, [`AraError::Plugin`] when the
    /// plug-in fails a call, [`AraError::Failed`] after an earlier failure.
    pub fn apply(&mut self, ops: &[GraphOp]) -> Result<ApplyOutcome, AraError> {
        self.usable()?;
        apply_ops(&self.graph, ops)?;
        if ops.is_empty() {
            return Ok(ApplyOutcome::default());
        }
        let access_off = self.switch_off_where_needed(ops)?;
        self.cycle(ops, None)?;
        let access_off = access_off
            .into_iter()
            .filter(|s| self.graph.sources.get(s).is_some_and(|g| !g.dormant))
            .collect();
        Ok(ApplyOutcome { access_off })
    }

    /// Sends `ops` as one edit cycle and restores the plug-in's state from `archive` inside it: the
    /// graph is made first (the archive holds states by persistent id, and only objects the
    /// graph has get theirs), then `restoreObjectsFromArchive` with no filter, then the cycle
    /// ends. `archive_id` is the id the archive was stored under; the plug-in must have it as its
    /// own archive id or among the older ones it lists, or nothing is sent. The plug-in reports
    /// no change after a restore, so the caller decides what to render again from its own
    /// records; sample access is switched on afterwards (outside the cycle), as after `apply`.
    ///
    /// A restore that fails (the plug-in answers false: a damaged archive) fails the document,
    /// like any failure inside an edit cycle; the text carries what the plug-in reported to the
    /// assert function meanwhile.
    ///
    /// # Errors
    /// [`AraError::ArchiveId`] for an id the plug-in does not read, [`AraError::Graph`] for a list
    /// the interface would refuse, [`AraError::Unsupported`] when the plug-in has no restore,
    /// [`AraError::Invalid`] for an archive past its bound, [`AraError::Plugin`] when the plug-in
    /// fails a call or the restore, [`AraError::Failed`] after an earlier failure.
    pub fn restore(
        &mut self,
        ops: &[GraphOp],
        archive: &[u8],
        archive_id: &str,
    ) -> Result<ApplyOutcome, AraError> {
        self.usable()?;
        if self.fns.restore.is_none() {
            return Err(AraError::Unsupported("restoreObjectsFromArchive"));
        }
        if !self.host.accepts_archive_id(archive_id) {
            return Err(AraError::ArchiveId(archive_id.to_string()));
        }
        if archive.len() > MAX_ARCHIVE_BYTES {
            return Err(AraError::Invalid(format!(
                "an archive of {} bytes is past the bound of {MAX_ARCHIVE_BYTES}",
                archive.len()
            )));
        }
        apply_ops(&self.graph, ops)?;
        let access_off = self.switch_off_where_needed(ops)?;
        self.cycle(ops, Some((archive.to_vec(), archive_id)))?;
        let access_off = access_off
            .into_iter()
            .filter(|s| self.graph.sources.get(s).is_some_and(|g| !g.dormant))
            .collect();
        Ok(ApplyOutcome { access_off })
    }

    /// `restoreObjectsFromArchive` with no filter, inside the cycle the caller opened.
    fn restore_step(&mut self, bytes: Vec<u8>, id: &str) -> Result<(), String> {
        let token = self.state.begin_archive_read(bytes, id)?;
        let mark = asserts_mark();
        let reader = ARAArchiveReaderHostRef(token as *mut c_void);
        let answer = call!(self, restore(reader, std::ptr::null()));
        self.state.end_archive_read();
        match answer {
            Ok(ok) if ok != kARAFalse => Ok(()),
            Ok(_) => {
                let words = asserts_since(mark);
                if words.is_empty() {
                    Err("restoreObjectsFromArchive failed".to_string())
                } else {
                    Err(format!(
                        "restoreObjectsFromArchive failed: {}",
                        words.join("; ")
                    ))
                }
            }
            Err(text) => Err(text),
        }
    }

    /// Switches sample access off for the sources the edits destroy, deactivate or change in
    /// frame count, rate or channel count; returns the ones that were on.
    fn switch_off_where_needed(&mut self, ops: &[GraphOp]) -> Result<Vec<SourceId>, AraError> {
        let mut wanted = Vec::new();
        for op in ops {
            match op {
                GraphOp::DropSource { id, .. } => wanted.push(*id),
                GraphOp::PutSource { id, spec } => {
                    if let Some(old) = self.graph.sources.get(id)
                        && (old.frames, old.rate, old.channels)
                            != (spec.frames, spec.rate, spec.channels)
                    {
                        wanted.push(*id);
                    }
                }
                _ => {}
            }
        }
        wanted.sort_unstable();
        wanted.dedup();
        let mut off = Vec::new();
        for id in wanted {
            if self.access(id) {
                self.enable_access(id, false)
                    .map_err(|e| AraError::Plugin(format!("access off: {e}")))?;
                off.push(id);
            }
        }
        Ok(off)
    }

    /// One edit cycle: begin, the edits, the restore from an archive when there is one, end, then
    /// the model update the plug-in may report in.
    fn cycle(&mut self, ops: &[GraphOp], archive: Option<(Vec<u8>, &str)>) -> Result<(), AraError> {
        let begin = call!(self, begin_editing());
        if let Err(text) = begin {
            return self.fail(text);
        }
        let mut result = Ok(());
        for (index, op) in ops.iter().enumerate() {
            let step = self.exec(op).and_then(|()| apply_op(&mut self.graph, op));
            if let Err(text) = step {
                result = Err(format!("edit {index}: {text}"));
                break;
            }
        }
        if let (Ok(()), Some((bytes, id))) = (&result, archive) {
            result = self.restore_step(bytes, id);
        }
        let end = call!(self, end_editing());
        self.notify();
        match (result, end) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(text), _) | (_, Err(text)) => self.fail(text),
        }
    }

    fn fail<T>(&mut self, text: String) -> Result<T, AraError> {
        if self.failed.is_none() {
            self.failed = Some(text.clone());
        }
        Err(AraError::Plugin(text))
    }

    /// Calls `notifyModelUpdates`: the one time the plug-in may report changes.
    fn notify(&mut self) {
        self.state.notifying.store(true, Ordering::Release);
        let _ = call!(self, notify_model_updates());
        self.state.notifying.store(false, Ordering::Release);
    }

    /// What one edit does to the plug-in. The graph still holds the state before the edit.
    #[allow(clippy::too_many_lines)]
    // Justification: one arm per kind of edit, each a short run of calls.
    fn exec(&mut self, op: &GraphOp) -> Result<(), String> {
        let rate = self.rate;
        match op {
            GraphOp::SetDocument { name } => {
                let props = DocumentProps::new(name);
                call!(self, update_document(props.as_ptr()))?;
            }
            GraphOp::PutContext { spec } => {
                // The content of a new context is readable from the moment it is created.
                match self.objects.context {
                    None => {
                        let token = self.state.token();
                        self.state.set_context(Some((spec.clone(), token)));
                        let props = ContextProps::new(&spec.name);
                        let made = call!(
                            self,
                            create_context(context_host_ref(token), props.as_ptr())
                        )?;
                        if made.is_null() {
                            return Err("createMusicalContext gave no context".to_string());
                        }
                        self.objects.context = Some((made, token));
                    }
                    Some((plugin, token)) => {
                        self.state.set_context(Some((spec.clone(), token)));
                        let before = self.graph.context.clone().unwrap_or_else(|| spec.clone());
                        if before.name != spec.name {
                            let props = ContextProps::new(&spec.name);
                            call!(self, update_context(plugin, props.as_ptr()))?;
                        }
                        if before.tempo != spec.tempo || before.bars != spec.bars {
                            call!(self, update_context_content(plugin, std::ptr::null(), 0))?;
                        }
                    }
                }
            }
            GraphOp::DropContext => {
                if let Some((plugin, _)) = self.objects.context.take() {
                    call!(self, destroy_context(plugin))?;
                }
                self.state.set_context(None);
            }
            GraphOp::PutSequence { id, spec } => {
                let (context, _) = self
                    .objects
                    .context
                    .ok_or("a sequence needs the musical context")?;
                let props = SequenceProps::new(spec, context);
                match self.objects.sequences.get(id) {
                    Some((plugin, _)) => {
                        call!(self, update_sequence(*plugin, props.as_ptr()))?;
                    }
                    None => {
                        let token = self.state.token();
                        let made = call!(
                            self,
                            create_sequence(
                                ARARegionSequenceHostRef(token as *mut c_void),
                                props.as_ptr()
                            )
                        )?;
                        if made.is_null() {
                            return Err("createRegionSequence gave no sequence".to_string());
                        }
                        self.objects.sequences.insert(*id, (made, token));
                    }
                }
            }
            GraphOp::DropSequence { id } => {
                if let Some((plugin, _)) = self.objects.sequences.remove(id) {
                    call!(self, destroy_sequence(plugin))?;
                }
            }
            GraphOp::PutSource { id, spec } => self.put_source(*id, spec)?,
            GraphOp::SourceContentChanged { id } => {
                let plugin = self.source_object(*id)?.plugin;
                call!(self, update_source_content(plugin, std::ptr::null(), 0))?;
            }
            GraphOp::DropSource { id, keep_for_undo } => {
                let object = self.source_object(*id)?;
                let (plugin, token) = (object.plugin, object.token);
                if object.entry.access.load(Ordering::Acquire) {
                    return Err(format!("source {} still has sample access", id.0));
                }
                if *keep_for_undo {
                    call!(self, deactivate_source(plugin, kARATrue))?;
                } else {
                    call!(self, destroy_source(plugin))?;
                    self.state.remove_source(token);
                    self.objects.sources.remove(id);
                }
            }
            GraphOp::PutModification { id, spec } => {
                let props = ModificationProps::new(spec);
                match self.objects.modifications.get(id).copied() {
                    Some((plugin, _)) => {
                        let before = self.graph.modifications.get(id);
                        if before.is_some_and(|m| m.dormant) {
                            call!(self, deactivate_modification(plugin, kARAFalse))?;
                        }
                        if before.is_none_or(|m| m.name != spec.name) {
                            call!(self, update_modification(plugin, props.as_ptr()))?;
                        }
                    }
                    None => {
                        let source = self.source_object(spec.source)?.plugin;
                        let token = self.state.add_modification(*id);
                        let made = call!(
                            self,
                            create_modification(
                                source,
                                ARAAudioModificationHostRef(token as *mut c_void),
                                props.as_ptr()
                            )
                        )?;
                        if made.is_null() {
                            self.state.remove_modification(token);
                            return Err("createAudioModification gave no modification".to_string());
                        }
                        self.objects.modifications.insert(*id, (made, token));
                    }
                }
            }
            GraphOp::CloneModification { id, from, spec } => {
                let original = self
                    .objects
                    .modifications
                    .get(from)
                    .map(|m| m.0)
                    .ok_or("the modification to clone is not there")?;
                let props = ModificationProps::new(spec);
                let token = self.state.add_modification(*id);
                let made = call!(
                    self,
                    clone_modification(
                        original,
                        ARAAudioModificationHostRef(token as *mut c_void),
                        props.as_ptr()
                    )
                )?;
                if made.is_null() {
                    self.state.remove_modification(token);
                    return Err("cloneAudioModification gave no modification".to_string());
                }
                self.objects.modifications.insert(*id, (made, token));
            }
            GraphOp::DropModification { id, keep_for_undo } => {
                let (plugin, token) = *self
                    .objects
                    .modifications
                    .get(id)
                    .ok_or("the modification is not there")?;
                if *keep_for_undo {
                    call!(self, deactivate_modification(plugin, kARATrue))?;
                } else {
                    call!(self, destroy_modification(plugin))?;
                    self.state.remove_modification(token);
                    self.objects.modifications.remove(id);
                }
            }
            GraphOp::PutRegion { id, spec } => {
                let sequence = self
                    .objects
                    .sequences
                    .get(&spec.sequence)
                    .map(|s| s.0)
                    .ok_or("the region's sequence is not there")?;
                let props = RegionProps::new(spec, sequence, rate);
                match self.objects.regions.get(id).copied() {
                    Some((plugin, _)) => call!(self, update_region(plugin, props.as_ptr()))?,
                    None => {
                        let modification = self
                            .objects
                            .modifications
                            .get(&spec.modification)
                            .map(|m| m.0)
                            .ok_or("the region's modification is not there")?;
                        let token = self.state.add_region(*id);
                        let made = call!(
                            self,
                            create_region(
                                modification,
                                ARAPlaybackRegionHostRef(token as *mut c_void),
                                props.as_ptr()
                            )
                        )?;
                        if made.is_null() {
                            self.state.remove_region(token);
                            return Err("createPlaybackRegion gave no region".to_string());
                        }
                        self.objects.regions.insert(*id, (made, token));
                    }
                }
            }
            GraphOp::DropRegion { id } => {
                if let Some((plugin, token)) = self.objects.regions.remove(id) {
                    call!(self, destroy_region(plugin))?;
                    self.state.remove_region(token);
                }
            }
        }
        Ok(())
    }

    fn source_object(&self, id: SourceId) -> Result<&SourceObject, String> {
        self.objects
            .sources
            .get(&id)
            .ok_or_else(|| format!("source {} is not there", id.0))
    }

    fn put_source(&mut self, id: SourceId, spec: &crate::graph::SourceSpec) -> Result<(), String> {
        let before = self.graph.sources.get(&id).cloned();
        match (before, self.objects.sources.get(&id)) {
            (Some(before), Some(object)) => {
                let (plugin, entry) = (object.plugin, Arc::clone(&object.entry));
                if before.dormant {
                    call!(self, deactivate_source(plugin, kARAFalse))?;
                }
                let audio_differs =
                    (
                        before.name.as_str(),
                        before.frames,
                        before.rate,
                        before.channels,
                    ) != (spec.name.as_str(), spec.frames, spec.rate, spec.channels);
                if audio_differs {
                    let props = SourceProps::new(spec);
                    call!(self, update_source(plugin, props.as_ptr()))?;
                }
                // The path is for the host's opener only: a change of nothing else makes no call.
                *entry.spec.lock().unwrap_or_else(PoisonError::into_inner) = spec.clone();
            }
            _ => {
                let (token, entry) = self.state.add_source(id, spec.clone());
                let props = SourceProps::new(spec);
                let made = call!(
                    self,
                    create_source(ARAAudioSourceHostRef(token as *mut c_void), props.as_ptr())
                );
                match made {
                    Ok(plugin) if !plugin.is_null() => {
                        self.objects.sources.insert(
                            id,
                            SourceObject {
                                plugin,
                                token,
                                entry,
                            },
                        );
                    }
                    Ok(_) => {
                        self.state.remove_source(token);
                        return Err("createAudioSource gave no source".to_string());
                    }
                    Err(text) => {
                        self.state.remove_source(token);
                        return Err(text);
                    }
                }
            }
        }
        Ok(())
    }

    // ----- sample access ---------------------------------------------------------------------------

    /// Lets the plug-in read the source's samples, or stops it: not an edit, outside edit cycles,
    /// synchronous. Switching it off ends the plug-in's analysis of the source (which starts
    /// again from nothing when access comes back) and has the plug-in close its readers before
    /// the call returns: do it only when the audio itself changes.
    ///
    /// # Errors
    /// The source is not in the document or is deactivated, or the document failed.
    pub fn set_access(&mut self, source: SourceId, on: bool) -> Result<(), AraError> {
        self.usable()?;
        match self.graph.sources.get(&source) {
            None => Err(AraError::Invalid(format!(
                "source {} is not in the document",
                source.0
            ))),
            Some(s) if s.dormant => Err(AraError::Invalid(format!(
                "source {} is deactivated",
                source.0
            ))),
            Some(_) => self.enable_access(source, on).map_err(AraError::Plugin),
        }
    }

    fn enable_access(&mut self, source: SourceId, on: bool) -> Result<(), String> {
        let object = self.source_object(source)?;
        let (plugin, entry) = (object.plugin, Arc::clone(&object.entry));
        if entry.access.load(Ordering::Acquire) == on {
            return Ok(());
        }
        if on {
            // The plug-in may open readers before the call returns.
            entry.access.store(true, Ordering::Release);
        }
        let result = call!(
            self,
            enable_access(plugin, if on { kARATrue } else { kARAFalse })
        );
        if !on || result.is_err() {
            entry.access.store(false, Ordering::Release);
        }
        result
    }

    // ----- questions and notifications -----------------------------------------------------------------

    /// Calls `notifyModelUpdates` and returns what the plug-in reported since the last poll:
    /// progress, changes of content, transport requests and notes of the host core.
    ///
    /// # Errors
    /// The document is destroyed or failed.
    pub fn poll(&mut self) -> Result<Vec<AraEvent>, AraError> {
        self.usable()?;
        self.notify();
        Ok(self.state.take_events())
    }

    /// Asks the plug-in whether a modification leaves its source's signal as it is. `None` when
    /// the plug-in's table does not reach that function. A plug-in may say no although nothing
    /// audible changed.
    ///
    /// # Errors
    /// The modification is not in the document, or the document failed.
    pub fn preserving(&mut self, modification: ModificationId) -> Result<Option<bool>, AraError> {
        self.usable()?;
        let plugin = self
            .objects
            .modifications
            .get(&modification)
            .map(|m| m.0)
            .ok_or_else(|| {
                AraError::Invalid(format!(
                    "modification {} is not in the document",
                    modification.0
                ))
            })?;
        if self.fns.preserving.is_none() {
            return Ok(None);
        }
        call!(self, preserving(plugin))
            .map(|b| Some(b != kARAFalse))
            .map_err(AraError::Plugin)
    }

    /// Asks the plug-in to analyse a source for the content types its factory lists.
    ///
    /// # Errors
    /// The source is not in the document, or the document failed.
    pub fn request_analysis(&mut self, source: SourceId) -> Result<(), AraError> {
        self.usable()?;
        let plugin = self
            .source_object(source)
            .map_err(AraError::Invalid)?
            .plugin;
        let types = self.host.content_types().to_vec();
        if types.is_empty() {
            return Ok(());
        }
        call!(self, request_analysis(plugin, types.len(), types.as_ptr())).map_err(AraError::Plugin)
    }

    /// Stores the whole document into bytes (`storeObjectsToArchive` with no filter), outside an
    /// edit cycle.
    ///
    /// # Errors
    /// The plug-in reports that storing failed (or the archive passed its bound).
    pub fn store(&mut self) -> Result<Vec<u8>, AraError> {
        self.usable()?;
        let mut archive = ArchiveBuffer { data: Vec::new() };
        let writer = ARAArchiveWriterHostRef(std::ptr::from_mut(&mut archive).cast());
        let ok = call!(self, store(writer, std::ptr::null())).map_err(AraError::Plugin)?;
        if ok == kARAFalse {
            return Err(AraError::Plugin("storeObjectsToArchive failed".to_string()));
        }
        Ok(archive.data)
    }

    // ----- the end -------------------------------------------------------------------------------------

    /// Ends the document: sample access off, the graph destroyed in one edit cycle, the plug-in's
    /// document controller destroyed and its registration forgotten. Refused while an instance
    /// bound to it is alive (nothing is changed then).
    ///
    /// # Errors
    /// [`AraError::InstancesAlive`] while a [`BindGuard`] is held. An error of the teardown
    /// itself is returned after the controller is destroyed all the same.
    pub fn destroy(&mut self) -> Result<(), AraError> {
        if self.destroyed {
            return Ok(());
        }
        let alive = self.guards.load(Ordering::SeqCst);
        if alive > 0 {
            return Err(AraError::InstancesAlive(alive));
        }
        if std::thread::current().id() != self.thread {
            return Err(AraError::Invalid(
                "an ARA document is used on the thread that made it".to_string(),
            ));
        }
        // No new instance can bind from now on.
        forget_ara_controller(self.id);
        let ids: Vec<SourceId> = self.objects.sources.keys().copied().collect();
        for id in ids {
            let _ = self.enable_access(id, false);
        }
        let mut outcome = Ok(());
        if self.failed.is_none() {
            let teardown = plan_teardown(&self.graph);
            if !teardown.is_empty() {
                outcome = self.cycle(&teardown, None);
            }
        }
        let _ = call!(self, destroy());
        self.destroyed = true;
        outcome
    }
}

impl Drop for DocumentController {
    fn drop(&mut self) {
        if self.destroyed {
            return;
        }
        if self.guards.load(Ordering::SeqCst) > 0 || std::thread::current().id() != self.thread {
            // An instance is bound (or the plug-in's thread rule would break): destroying the
            // document now would pull it from under the instance. Keep everything alive instead.
            std::mem::forget(Arc::clone(&self.state));
            std::mem::forget(Rc::clone(&self.host));
            std::mem::forget(self.host_instance.take());
            return;
        }
        let _ = self.destroy();
    }
}
