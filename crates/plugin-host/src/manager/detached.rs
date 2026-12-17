//! Detached instances: plugin instances that are in no device and no engine.
//!
//! A rack plugin is a [`crate::PluginDevice`] the engine runs. A detached instance has no device:
//! whoever created it drives its processor (a worker thread that renders offline, a thread that
//! feeds a preview), and the instance's main-thread half stays with the manager like any other.
//! Everything the manager does for the instances of devices it does for these:
//!
//! * **Creation** is polled like a device's ([`PluginManager::begin_create_detached`] and
//!   [`PluginManager::poll_create_detached`]) so a plugin that loads in another process does not
//!   hold the caller up, and [`PluginManager::instantiate_detached`] is the blocking form.
//!   The instance is created inactive, bound to an ARA document when the options say so, before
//!   anything else is asked of the plugin.
//! * **Events** (parameter edits, editor requests, logs, a crash) come out of
//!   [`PluginManager::poll`] with the instance's id, and so do NOT RESPONDING and RESPONDING.
//!   A request to restart is not honoured (the owner holds the processor and restarts it):
//!   it is reported as a log line.
//! * **Loss.** A plugin whose process ended is reported as crashed and every call on it fails.
//! * **Leaving.** Dropping the [`DetachedProcessor`] ends the instance as dropping a device does
//!   (the processor goes to the reaper, the plugin is deactivated and its process ended across
//!   polls, [`ManagerEvent::Destroyed`] follows), and [`PluginManager::destroy_detached`] ends one
//!   that is inactive. Both leave through the same leaving list, which the exit wait of the
//!   manager's drop also covers.

use super::{
    CaptureSlot, InstantiateRequest, Leave, Leaver, Leaving, LoadSlot, Managed, ManagerError,
    ManagerEvent, PendingInstance, Phase, PluginInstance, PluginManager, Storm,
};
use crate::ara::{AraRegionRef, AraSelection, AraSequenceRef, InstantiateOptions};
use crate::backend::{
    ActivateConfig, BackendError, HostHandle, PluginIo, PluginProcessor, ProcessStatus, SleepRule,
    TailLength,
};
use crate::slot::{InstanceId, ManagerEnd, PluginSlot, ReapItem, ReaperQueue, plugin_channel};
use crate::threads::assert_main_thread;
use atomik_core::BATCH;
use atomik_device_sdk::{PluginLayout, RunMode};

/// What a detached instance is, when its creation is done.
#[derive(Debug, Clone)]
pub struct DetachedHandle {
    /// The instance id: what its events and every call on the manager name it by.
    pub id: InstanceId,
    /// The plugin's layout.
    pub layout: PluginLayout,
    /// The plugin has an editor.
    pub has_gui: bool,
}

/// A creation started by [`PluginManager::begin_create_detached`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DetachedTicket(u64);

/// Where the creation of a detached instance is.
pub(super) struct DetachedCreation {
    request: InstantiateRequest,
    options: InstantiateOptions,
    stage: DetachedStage,
}

enum DetachedStage {
    /// The backend creates the instance when the ticket is first polled (and blocks).
    Sync,
    /// The plugin is starting in another process.
    Starting {
        pending: Box<dyn PendingInstance>,
        end: ManagerEnd,
    },
}

/// The audio half of a detached instance. The caller runs it where it likes (not on the thread
/// that owns the manager) and gives it back with [`PluginManager::deactivate_detached`]; letting
/// it drop instead ends the instance, as dropping a device does.
pub struct DetachedProcessor {
    inner: Option<Box<dyn PluginProcessor>>,
    slot: PluginSlot,
    reaper: ReaperQueue,
}

impl DetachedProcessor {
    /// The processor the instance gave, which a deactivation hands back to it.
    fn into_inner(mut self) -> Option<Box<dyn PluginProcessor>> {
        self.inner.take()
    }

    /// The instance this is the audio half of.
    pub fn instance(&self) -> InstanceId {
        self.slot.id()
    }
}

impl std::fmt::Debug for DetachedProcessor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DetachedProcessor")
            .field("instance", &self.slot.id())
            .finish()
    }
}

impl PluginProcessor for DetachedProcessor {
    fn start_processing(&mut self) -> bool {
        self.inner.as_mut().is_some_and(|p| p.start_processing())
    }

    fn stop_processing(&mut self) {
        if let Some(p) = self.inner.as_mut() {
            p.stop_processing();
        }
    }

    fn reset(&mut self) {
        if let Some(p) = self.inner.as_mut() {
            p.reset();
        }
    }

    fn process(&mut self, io: &mut PluginIo<'_>) -> ProcessStatus {
        match self.inner.as_mut() {
            Some(p) => p.process(io),
            None => ProcessStatus::Lost,
        }
    }

    fn sleep_rule(&self) -> SleepRule {
        self.inner
            .as_ref()
            .map_or(SleepRule::PluginDecides, |p| p.sleep_rule())
    }

    fn tail_samples(&self) -> TailLength {
        self.inner
            .as_ref()
            .map_or(TailLength::Finite(0), |p| p.tail_samples())
    }

    fn wake_requested(&self) -> bool {
        self.inner.as_ref().is_some_and(|p| p.wake_requested())
    }
}

impl Drop for DetachedProcessor {
    /// The plugin must be destroyed on the main thread, not on whatever thread drops the
    /// processor: it goes to the reaper queue, which the manager's poll drains. Always posted,
    /// so the manager learns the instance is gone even when the processor is not with it.
    fn drop(&mut self) {
        if let Some(inner) = self.inner.take() {
            self.reaper.post(ReapItem {
                slot: self.slot.clone(),
                processor: Some(inner),
            });
        }
    }
}

impl PluginManager {
    /// Creates a detached instance and waits for it (see the module docs).
    ///
    /// # Errors
    /// [`ManagerError::NoBackend`], or what the backend could not make (a binding the format
    /// refuses included).
    pub fn instantiate_detached(
        &mut self,
        request: &InstantiateRequest,
        options: InstantiateOptions,
    ) -> Result<DetachedHandle, ManagerError> {
        assert_main_thread("PluginManager::instantiate_detached");
        let id = self.next_id;
        let (_device_end, end) = plugin_channel(InstanceId(id));
        let backend = self
            .backends
            .iter()
            .find(|b| b.format() == request.plugin.format)
            .ok_or(ManagerError::NoBackend(request.plugin.format))?;
        let instance = backend.instantiate_with(
            &request.plugin,
            HostHandle::with_budget(end.messenger(), self.soft.clone()),
            options,
        )?;
        self.next_id += 1;
        self.install_detached(request, instance, end)
    }

    /// Starts creating a detached instance and returns at once;
    /// [`PluginManager::poll_create_detached`] moves it on. A backend that cannot start in the
    /// background (a plugin loaded into this process) creates the instance in the poll that
    /// first asks, which then blocks.
    ///
    /// # Errors
    /// [`ManagerError::NoBackend`], or what the backend could not start.
    pub fn begin_create_detached(
        &mut self,
        request: &InstantiateRequest,
        options: InstantiateOptions,
    ) -> Result<DetachedTicket, ManagerError> {
        assert_main_thread("PluginManager::begin_create_detached");
        let backend = self
            .backends
            .iter()
            .find(|b| b.format() == request.plugin.format)
            .ok_or(ManagerError::NoBackend(request.plugin.format))?;
        let id = self.next_id;
        let (_device_end, end) = plugin_channel(InstanceId(id));
        let pending = backend.begin_instantiate_with(
            &request.plugin,
            HostHandle::with_budget(end.messenger(), self.soft.clone()),
            options,
        )?;
        let stage = match pending {
            Some(pending) => {
                // The id belongs to this start: the next one gets another.
                self.next_id += 1;
                DetachedStage::Starting { pending, end }
            }
            None => DetachedStage::Sync,
        };
        let ticket = DetachedTicket(self.next_ticket);
        self.next_ticket += 1;
        self.creating_detached.insert(
            ticket.0,
            DetachedCreation {
                request: request.clone(),
                options,
                stage,
            },
        );
        Ok(ticket)
    }

    /// Moves a creation on without blocking: `None` while the plugin is not ready, then the
    /// handle or the error. The answer spends the ticket.
    pub fn poll_create_detached(
        &mut self,
        ticket: DetachedTicket,
    ) -> Option<Result<DetachedHandle, ManagerError>> {
        assert_main_thread("PluginManager::poll_create_detached");
        let DetachedCreation {
            request,
            options,
            stage,
        } = self.creating_detached.remove(&ticket.0)?;
        match stage {
            DetachedStage::Sync => Some(self.instantiate_detached(&request, options)),
            DetachedStage::Starting { mut pending, end } => match pending.poll() {
                None => {
                    self.creating_detached.insert(
                        ticket.0,
                        DetachedCreation {
                            request,
                            options,
                            stage: DetachedStage::Starting { pending, end },
                        },
                    );
                    None
                }
                Some(Err(e)) => Some(Err(e.into())),
                Some(Ok(instance)) => Some(self.install_detached(&request, instance, end)),
            },
        }
    }

    /// Abandons a creation: a plugin that was starting in another process ends (the end is
    /// polled, not waited for).
    pub fn cancel_create_detached(&mut self, ticket: DetachedTicket) {
        assert_main_thread("PluginManager::cancel_create_detached");
        if let Some(creation) = self.creating_detached.remove(&ticket.0) {
            self.leaving.extend(creation.into_leaving());
            self.advance_leaving();
        }
    }

    /// Registers a detached instance the backend made: its state is restored when the request has
    /// one, it is listed (events, loss, the exit wait) and stays inactive.
    fn install_detached(
        &mut self,
        request: &InstantiateRequest,
        mut instance: Box<dyn PluginInstance>,
        end: ManagerEnd,
    ) -> Result<DetachedHandle, ManagerError> {
        let id = end.slot().id();
        if let Some(state) = &request.state
            && let Err(e) = instance.restore_state(state)
        {
            // Nothing is listed yet: the instance ends the way an abandoned creation does.
            self.leaving.extend(Leaving::of_instance(id, instance, end));
            self.advance_leaving();
            return Err(e.into());
        }
        let handle = DetachedHandle {
            id,
            layout: instance.layout().clone(),
            has_gui: instance.has_gui(),
        };
        let cfg = ActivateConfig {
            sample_rate: request.sample_rate,
            frames: BATCH as u32,
            mode: request.mode,
        };
        let latency = instance.latency_frames();
        end.slot().set_latency(latency, cfg.sample_rate);
        self.instances.insert(
            id,
            Managed {
                plugin: request.plugin.clone(),
                instance,
                end,
                cfg,
                layout: handle.layout.clone(),
                latency,
                phase: Phase::Inactive,
                retained: false,
                parked: false,
                editor_opening: false,
                deferred_restart: false,
                capture: CaptureSlot::default(),
                load: LoadSlot::default(),
                not_responding: None,
                layout_changed: false,
                again: false,
                reattach: None,
                storm: Storm::default(),
                pins: self.pins_of(&request.plugin),
                detached: true,
            },
        );
        Ok(handle)
    }

    fn detached(&mut self, id: InstanceId) -> Result<&mut Managed, ManagerError> {
        let m = self.get(id)?;
        if m.detached {
            Ok(m)
        } else {
            Err(ManagerError::UnknownInstance(id))
        }
    }

    /// Activates a detached instance (waits for the plugin) and gives its processor.
    ///
    /// # Errors
    /// Not a detached instance, already active, or what the plugin said.
    pub fn activate_detached(
        &mut self,
        id: InstanceId,
        mode: RunMode,
    ) -> Result<DetachedProcessor, ManagerError> {
        assert_main_thread("PluginManager::activate_detached");
        let reaper = self.reaper.clone();
        let m = self.detached(id)?;
        if m.phase == Phase::Running {
            return Err(ManagerError::InUse(id));
        }
        if m.instance.is_lost() {
            return Err(BackendError::Failed(super::LOST.to_string()).into());
        }
        m.cfg.mode = mode;
        let cfg = m.cfg;
        let processor = m.instance.activate(&cfg)?;
        m.phase = Phase::Running;
        Ok(DetachedProcessor {
            inner: Some(processor),
            slot: m.end.slot().clone(),
            reaper,
        })
    }

    /// Takes the processor back and deactivates the plugin (waits for it). The instance stays
    /// and can be activated again.
    ///
    /// # Errors
    /// Not a detached instance, or the processor is another instance's.
    pub fn deactivate_detached(
        &mut self,
        id: InstanceId,
        processor: DetachedProcessor,
    ) -> Result<(), ManagerError> {
        assert_main_thread("PluginManager::deactivate_detached");
        if processor.slot.id() != id {
            return Err(ManagerError::UnknownInstance(id));
        }
        let m = self.detached(id)?;
        if let Some(inner) = processor.into_inner() {
            m.instance.deactivate(inner);
        }
        m.phase = Phase::Inactive;
        Ok(())
    }

    /// Tells an ARA playback renderer which regions to render: only while the instance is
    /// inactive.
    ///
    /// # Errors
    /// Not a detached instance, active, not bound as a playback renderer, or what the plugin
    /// said.
    pub fn ara_set_playback_regions(
        &mut self,
        id: InstanceId,
        regions: &[AraRegionRef],
    ) -> Result<(), ManagerError> {
        assert_main_thread("PluginManager::ara_set_playback_regions");
        let m = self.detached(id)?;
        if m.phase == Phase::Running {
            return Err(ManagerError::InUse(id));
        }
        if m.instance.is_lost() {
            return Err(BackendError::Failed(super::LOST.to_string()).into());
        }
        m.instance.ara_set_playback_regions(regions)?;
        Ok(())
    }

    /// Tells an ARA editor renderer which region sequences it may preview. Allowed while the
    /// instance runs: the editor renderer's scope may change at any time.
    ///
    /// # Errors
    /// Not a detached instance, lost, not bound as an editor renderer, or what the plugin said.
    pub fn ara_set_editor_scope(
        &mut self,
        id: InstanceId,
        sequences: &[AraSequenceRef],
    ) -> Result<(), ManagerError> {
        assert_main_thread("PluginManager::ara_set_editor_scope");
        let m = self.detached(id)?;
        if m.instance.is_lost() {
            return Err(BackendError::Failed(super::LOST.to_string()).into());
        }
        m.instance.ara_set_editor_scope(sequences)?;
        Ok(())
    }

    /// Tells an ARA editor view what the host has selected (an empty selection included).
    ///
    /// # Errors
    /// Not a detached instance, lost, not bound as an editor view, or what the plugin said.
    pub fn ara_select(
        &mut self,
        id: InstanceId,
        selection: &AraSelection,
    ) -> Result<(), ManagerError> {
        assert_main_thread("PluginManager::ara_select");
        let m = self.detached(id)?;
        if m.instance.is_lost() {
            return Err(BackendError::Failed(super::LOST.to_string()).into());
        }
        m.instance.ara_select(selection)?;
        Ok(())
    }

    /// Ends a detached instance that is inactive: it leaves like a device's instance does.
    ///
    /// # Errors
    /// Not a detached instance, or it is active (drop its processor to end it then).
    pub fn destroy_detached(&mut self, id: InstanceId) -> Result<(), ManagerError> {
        assert_main_thread("PluginManager::destroy_detached");
        if self.detached(id)?.phase == Phase::Running {
            return Err(ManagerError::InUse(id));
        }
        if let Some(m) = self.instances.remove(&id) {
            self.leave(id, m, None);
        }
        self.queued.push(ManagerEvent::Destroyed(id));
        self.advance_leaving();
        Ok(())
    }

    /// True for an instance made detached.
    pub fn is_detached(&self, id: InstanceId) -> bool {
        self.instances.get(&id).is_some_and(|m| m.detached)
    }
}

impl DetachedCreation {
    /// What a creation that is abandoned has started and must end.
    pub(super) fn into_leaving(self) -> Option<Leaving> {
        match self.stage {
            DetachedStage::Sync => None,
            DetachedStage::Starting { pending, end } => Some(Leaving {
                id: end.slot().id(),
                what: Leaver::Pending(pending),
                step: Leave::Ending,
                begun: false,
                end: Some(end),
            }),
        }
    }
}

impl Leaving {
    /// An instance that was made and never listed: it is deactivated if it has to be (it was
    /// never activated) and its process ended.
    fn of_instance(
        id: InstanceId,
        instance: Box<dyn PluginInstance>,
        end: ManagerEnd,
    ) -> Option<Self> {
        Some(Self {
            id,
            what: Leaver::Instance(instance),
            step: Leave::Ending,
            begun: false,
            end: Some(end),
        })
    }
}
