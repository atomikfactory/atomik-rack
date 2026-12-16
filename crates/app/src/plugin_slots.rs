//! The plugin slot: everything the app knows about one plugin device's instance.
//!
//! A **plugin slot** says whether the device is queued, starting, live, crashed or a stand-in,
//! and keeps the facts that outlive those states (the reload history, a state that must not be
//! captured over, the user's LOAD ANYWAY). [`PluginSlots`] is the only writer of them: the app
//! core feeds it what happened (a manager event, a user action, the result of a host call) and
//! carries out what it answers ([`SlotEffect`]).
//!
//! The slots never call the plugin host, the settings, the log or the engine. A device that has
//! no slot, or a slot with no state, is a **stand-in** nobody tried to load: whether it reads
//! MISSING, QUARANTINED or nothing at all is the catalog's business, not the slot's.
//!
//! # What is kept where
//!
//! * `slots`: the [`PluginSlot`] of each device, by flat key.
//! * `owners`: the device each live or crashed instance belongs to (the reverse of the
//!   slots' instances).
//! * `queue`: the devices whose instance waits to be created, in the order they attach. A key
//!   is in the queue exactly when its slot is [`SlotState::Queued`] or [`SlotState::Starting`].
//! * `loaded` and `bad`: what is known of an instance for as long as the manager holds it, which
//!   can be longer than its device holds it (an instance that was let go is destroyed later).

use atomik_device_sdk::{DeviceDescriptor, PluginRef};
use atomik_model::DeviceKey;
use atomik_plugin_host::{CreateTicket, InUsePlugin, InstanceId};
use atomik_ui::plugin_data::PluginDeviceStatus;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// How many times in a row a plugin that stopped answering audio is reloaded without the user.
pub(crate) const MAX_AUTO_RELOADS: u8 = 2;

/// How long a plugin must have run, from the moment its instance was ready, for its crash to be
/// answered by one automatic reload: a plugin that dies while it loads or at once after would
/// only die again, so it stays CRASHED for the user to decide.
pub(crate) const CRASH_RELOAD_MIN_ALIVE_SECS: f64 = 10.0;

/// How long after an automatic reload a second crash of the same device is not answered by
/// another one: a plugin that crashes every time (a bad state, a passage it cannot render) shows
/// the pattern within one attempt and is not looped, and short enough that a one-off crash
/// earlier in the session does not use up the allowance of a plugin that has behaved since.
pub(crate) const CRASH_RELOAD_WINDOW_SECS: f64 = 300.0;

/// A pending device whose plugin is loading.
#[derive(Debug)]
pub(crate) struct Starting {
    /// The creation the manager runs.
    pub ticket: CreateTicket,
    /// The plugin the creation was started for.
    pub plugin: PluginRef,
    /// When the creation was started.
    pub began: std::time::Instant,
    /// How long `begin_create` took (the process starts).
    pub spawn: std::time::Duration,
}

/// Why a stand-in has no instance although a load was tried or asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StandInWhy {
    /// The user skipped the creation: nothing queues it again until RELOAD.
    Skipped,
    /// The instance could not be created (or its saved state could not be restored): the reason.
    Failed(String),
}

/// Where one plugin device's instance is.
#[derive(Debug)]
pub(crate) enum SlotState {
    /// No running instance. The device keeps its saved state.
    StandIn {
        /// Why there is none.
        why: StandInWhy,
    },
    /// The instance waits in the creation queue.
    Queued,
    /// The plugin process is loading.
    Starting(Starting),
    /// The instance runs (or is parked while no engine device carries it).
    Live {
        /// The instance.
        instance: InstanceId,
        /// The descriptor the engine device of the instance was built with.
        built: &'static DeviceDescriptor,
        /// When (frame clock) the instance became ready: how long it ran before a crash.
        ready_at: f64,
        /// The instance lives parked and its device is a stand-in until an engine takes it.
        offline: bool,
        /// Why the instance failed although it still runs (a restore that failed, a restart
        /// that failed, an error status): the panel shows it next to the live device.
        fault: Option<String>,
    },
    /// The plugin process ended. The dead instance stays until the manager says it was
    /// destroyed.
    Crashed {
        /// The dead instance.
        instance: InstanceId,
        /// The descriptor the engine device of the instance was built with.
        built: &'static DeviceDescriptor,
        /// What the process left: the reason, the exit code or signal and its last lines.
        reason: String,
    },
}

/// What the app knows about one plugin device's instance.
#[derive(Debug, Default)]
pub(crate) struct PluginSlot {
    /// Where the instance is; `None` when no load was tried (the facts below can outlive a
    /// state).
    state: Option<SlotState>,
    /// How many times a hung plugin was reloaded by itself since the user last pressed RELOAD.
    hang_reloads: u8,
    /// When (frame clock) the device was last reloaded by itself after its plugin process
    /// crashed, until the user presses RELOAD or the device goes.
    crash_reload_at: Option<f64>,
    /// The saved state failed to restore: the blob is kept, never captured over.
    no_capture: bool,
    /// The user chose to load the device although its plugin is quarantined.
    load_anyway: bool,
}

impl PluginSlot {
    /// True when the slot holds nothing worth keeping.
    fn is_empty(&self) -> bool {
        self.state.is_none()
            && self.hang_reloads == 0
            && self.crash_reload_at.is_none()
            && !self.no_capture
            && !self.load_anyway
    }

    /// The instance the slot holds, live or dead.
    fn instance(&self) -> Option<InstanceId> {
        match self.state {
            Some(SlotState::Live { instance, .. } | SlotState::Crashed { instance, .. }) => {
                Some(instance)
            }
            _ => None,
        }
    }

    /// True while the slot is in the creation queue.
    fn is_pending(&self) -> bool {
        matches!(self.state, Some(SlotState::Queued | SlotState::Starting(_)))
    }

    /// What the state becomes when its instance is let go: a fault that was shown stays as the
    /// reason of the stand-in, anything else leaves no state.
    fn after_instance(state: Option<SlotState>) -> Option<SlotState> {
        match state {
            Some(SlotState::Live {
                fault: Some(reason),
                ..
            }) => Some(SlotState::StandIn {
                why: StandInWhy::Failed(reason),
            }),
            _ => None,
        }
    }
}

/// Why an automatic reload was not made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The plugin is quarantined.
    Quarantined,
    /// The plugin ran for less than [`CRASH_RELOAD_MIN_ALIVE_SECS`] before it crashed.
    RanTooShort,
    /// It crashed again less than [`CRASH_RELOAD_WINDOW_SECS`] after its automatic reload.
    CrashedAgain,
    /// An export or a bounce is rendering.
    Rendering,
    /// It hung [`MAX_AUTO_RELOADS`] times in a row.
    HungAgain,
}

/// What the app core does after the slot decided on a crash or a hang.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SlotEffect {
    /// Reload the device from its last state (the slot counted it).
    Reload,
    /// Do not reload: the device stays crashed for the user to decide.
    ReloadRefused(Refusal),
}

/// What the app core tells the slots a device's panel needs that only the plugin host knows.
pub(crate) struct StatusInputs<'a> {
    /// Why the instances wait for the engine (audio is off), or `None` when an engine runs.
    pub waiting: Option<String>,
    /// Whether the instance has an editor window.
    pub has_editor: &'a dyn Fn(InstanceId) -> bool,
    /// What the instance did not answer in time, if it did not.
    pub not_responding: &'a dyn Fn(InstanceId) -> Option<String>,
    /// The size and the limit of a state that is over a cap.
    pub state_too_large: Option<(u64, u64)>,
}

/// What the slot says about a device's panel.
#[derive(Debug, PartialEq)]
pub(crate) enum SlotStatus {
    /// The slot decides the whole status.
    Settled(PluginDeviceStatus),
    /// The device is a stand-in that is not loading: the catalog decides (MISSING, QUARANTINED,
    /// FAILED), with the reason of a failed load if there is one.
    Catalog {
        /// Why the instance could not be created.
        failed: Option<String>,
    },
}

/// What a destroyed instance leaves for the app core to report.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Destroyed {
    /// The instance never crashed or failed.
    pub ended_well: bool,
    /// The plugin the instance ran, if it was recorded.
    pub info: Option<InUsePlugin>,
}

/// The slots of every plugin device, the creation queue and the instance records.
#[derive(Debug, Default)]
pub(crate) struct PluginSlots {
    /// The slot of each plugin device that has a state or a fact worth keeping.
    slots: BTreeMap<DeviceKey, PluginSlot>,
    /// The device each live or crashed instance belongs to.
    owners: BTreeMap<InstanceId, DeviceKey>,
    /// Devices whose instance is queued or starting, in the order they attach.
    queue: VecDeque<DeviceKey>,
    /// What each instance the manager holds is: the plugin and its file.
    loaded: BTreeMap<InstanceId, InUsePlugin>,
    /// Instances that crashed or failed: their end is not a success.
    bad: BTreeSet<InstanceId>,
}

impl PluginSlots {
    /// No slots.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    // ------------------------------------------------------------------ private helpers

    /// The slot of `key`, made when there is none.
    fn slot_mut(&mut self, key: &DeviceKey) -> &mut PluginSlot {
        self.slots.entry(key.clone()).or_default()
    }

    /// Takes the slot of `key` away when it holds nothing.
    fn tidy(&mut self, key: &DeviceKey) {
        if self.slots.get(key).is_some_and(PluginSlot::is_empty) {
            self.slots.remove(key);
        }
    }

    /// The state of `key`, mutably (no slot, no state).
    fn state_mut(&mut self, key: &DeviceKey) -> Option<&mut SlotState> {
        self.slots.get_mut(key)?.state.as_mut()
    }

    // ------------------------------------------------------------------ what is known

    /// The instance behind `key`, live or dead.
    pub(crate) fn instance_of(&self, key: &DeviceKey) -> Option<InstanceId> {
        self.slots.get(key)?.instance()
    }

    /// The device an instance belongs to.
    pub(crate) fn owner_of(&self, id: InstanceId) -> Option<&DeviceKey> {
        self.owners.get(&id)
    }

    /// Every device that holds an instance, by key, with the instance.
    pub(crate) fn instances(&self) -> impl Iterator<Item = (&DeviceKey, InstanceId)> {
        self.slots
            .iter()
            .filter_map(|(key, slot)| Some((key, slot.instance()?)))
    }

    /// True when any device holds an instance.
    pub(crate) fn has_instances(&self) -> bool {
        !self.owners.is_empty()
    }

    /// What the instance `id` is, as long as the manager holds it.
    pub(crate) fn in_use(&self, id: InstanceId) -> Option<&InUsePlugin> {
        self.loaded.get(&id)
    }

    /// The devices whose instance waits to be created or is loading, in queue order.
    pub(crate) fn pending(&self) -> &VecDeque<DeviceKey> {
        &self.queue
    }

    /// True while the instance of `key` waits to be created or is loading.
    pub(crate) fn is_pending(&self, key: &DeviceKey) -> bool {
        self.slots.get(key).is_some_and(PluginSlot::is_pending)
    }

    /// How many pending devices have their plugin process started.
    pub(crate) fn starting_count(&self) -> usize {
        self.slots
            .values()
            .filter(|s| matches!(s.state, Some(SlotState::Starting(_))))
            .count()
    }

    /// The creation started for `key`, if its plugin process is loading.
    pub(crate) fn ticket_of(&self, key: &DeviceKey) -> Option<CreateTicket> {
        match self.slots.get(key)?.state {
            Some(SlotState::Starting(Starting { ticket, .. })) => Some(ticket),
            _ => None,
        }
    }

    /// True when the user skipped the creation of `key`.
    pub(crate) fn is_skipped(&self, key: &DeviceKey) -> bool {
        matches!(
            self.slots.get(key).and_then(|s| s.state.as_ref()),
            Some(SlotState::StandIn {
                why: StandInWhy::Skipped
            })
        )
    }

    /// Why the device is FAILED: a creation that failed, or a live instance that carries a
    /// fault.
    pub(crate) fn failure(&self, key: &DeviceKey) -> Option<&str> {
        match self.slots.get(key)?.state.as_ref()? {
            SlotState::StandIn {
                why: StandInWhy::Failed(reason),
            } => Some(reason),
            SlotState::Live { fault, .. } => fault.as_deref(),
            _ => None,
        }
    }

    /// Why the device is CRASHED (its process ended), if it is.
    pub(crate) fn crash(&self, key: &DeviceKey) -> Option<&str> {
        match self.slots.get(key)?.state.as_ref()? {
            SlotState::Crashed { reason, .. } => Some(reason),
            _ => None,
        }
    }

    /// True while the instance of `key` is parked behind a stand-in.
    pub(crate) fn is_offline(&self, key: &DeviceKey) -> bool {
        matches!(
            self.slots.get(key).and_then(|s| s.state.as_ref()),
            Some(SlotState::Live { offline: true, .. })
        )
    }

    /// The devices whose instance is parked, by key.
    pub(crate) fn offline_keys(&self) -> Vec<DeviceKey> {
        self.slots
            .iter()
            .filter(|(key, _)| self.is_offline(key))
            .map(|(key, _)| key.clone())
            .collect()
    }

    /// How many instances are parked.
    pub(crate) fn offline_count(&self) -> usize {
        self.slots.keys().filter(|key| self.is_offline(key)).count()
    }

    /// The descriptor the engine device behind `key` was built with.
    pub(crate) fn built(&self, key: &DeviceKey) -> Option<&'static DeviceDescriptor> {
        match self.slots.get(key)?.state.as_ref()? {
            SlotState::Live { built, .. } | SlotState::Crashed { built, .. } => Some(built),
            _ => None,
        }
    }

    /// The descriptor each device that holds an instance was built with.
    pub(crate) fn built_all(
        &self,
    ) -> impl Iterator<Item = (&DeviceKey, &'static DeviceDescriptor)> {
        self.slots
            .keys()
            .filter_map(|key| Some((key, self.built(key)?)))
    }

    /// True when the saved state of `key` failed to restore: it is never captured over.
    pub(crate) fn no_capture(&self, key: &DeviceKey) -> bool {
        self.slots.get(key).is_some_and(|s| s.no_capture)
    }

    /// True when the user chose to load `key` although its plugin is quarantined.
    pub(crate) fn load_anyway(&self, key: &DeviceKey) -> bool {
        self.slots.get(key).is_some_and(|s| s.load_anyway)
    }

    /// What the panel of `key` shows, as far as the slot knows.
    pub(crate) fn status(&self, key: &DeviceKey, inputs: &StatusInputs) -> SlotStatus {
        let running = |instance: InstanceId, offline, failed, crashed| PluginDeviceStatus {
            has_editor: (inputs.has_editor)(instance),
            missing: None,
            failed,
            crashed,
            not_responding: (inputs.not_responding)(instance),
            skipped: false,
            quarantined: None,
            // After an engine restart the device is a stand-in until the plugin is active.
            loading: inputs.waiting.is_none() && offline,
            waiting: inputs.waiting.clone(),
            state_too_large: inputs.state_too_large,
        };
        match self.slots.get(key).and_then(|s| s.state.as_ref()) {
            Some(SlotState::Live {
                instance,
                offline,
                fault,
                ..
            }) => SlotStatus::Settled(running(*instance, *offline, fault.clone(), None)),
            Some(SlotState::Crashed {
                instance, reason, ..
            }) => SlotStatus::Settled(running(*instance, false, None, Some(reason.clone()))),
            Some(SlotState::Queued | SlotState::Starting(_)) => {
                SlotStatus::Settled(PluginDeviceStatus {
                    loading: true,
                    ..PluginDeviceStatus::default()
                })
            }
            // The user skipped the load: a stand-in with its saved state, RELOAD tries again.
            Some(SlotState::StandIn {
                why: StandInWhy::Skipped,
            }) => SlotStatus::Settled(PluginDeviceStatus {
                skipped: true,
                ..PluginDeviceStatus::default()
            }),
            Some(SlotState::StandIn {
                why: StandInWhy::Failed(reason),
            }) => SlotStatus::Catalog {
                failed: Some(reason.clone()),
            },
            None => SlotStatus::Catalog { failed: None },
        }
    }

    // ------------------------------------------------------------------ the creation queue

    /// Queues the creation of an instance for `key` (a stand-in's failure or skip is over). False
    /// when the device holds an instance or is queued already.
    pub(crate) fn queue(&mut self, key: &DeviceKey) -> bool {
        if self.instance_of(key).is_some() || self.is_pending(key) {
            return false;
        }
        self.slot_mut(key).state = Some(SlotState::Queued);
        self.queue.push_back(key.clone());
        true
    }

    /// Takes `key` out of the queue: a device that no longer needs an instance, or whose creation
    /// is over. A creation that was started must be taken first ([`Self::take_starting`]).
    pub(crate) fn dequeue(&mut self, key: &DeviceKey) {
        self.queue.retain(|k| k != key);
        if let Some(slot) = self.slots.get_mut(key)
            && slot.is_pending()
        {
            slot.state = None;
        }
        self.tidy(key);
    }

    /// Empties the queue: the devices are queued again when their stand-ins are inserted.
    pub(crate) fn clear_pending(&mut self) {
        for key in std::mem::take(&mut self.queue) {
            if let Some(slot) = self.slots.get_mut(&key)
                && slot.is_pending()
            {
                slot.state = None;
            }
            self.tidy(&key);
        }
    }

    /// Records that the plugin process of the queued device `key` was started.
    pub(crate) fn begin_starting(&mut self, key: &DeviceKey, starting: Starting) {
        if self.is_pending(key) {
            self.slot_mut(key).state = Some(SlotState::Starting(starting));
        }
    }

    /// Takes the started creation of `key` back: the device is queued again (the caller decides
    /// whether it leaves the queue).
    pub(crate) fn take_starting(&mut self, key: &DeviceKey) -> Option<Starting> {
        let state = self.state_mut(key)?;
        if !matches!(state, SlotState::Starting(_)) {
            return None;
        }
        match std::mem::replace(state, SlotState::Queued) {
            SlotState::Starting(starting) => Some(starting),
            _ => None,
        }
    }

    /// Takes the started creations of `only` (of every device with `None`) back.
    pub(crate) fn take_all_starting(&mut self, only: Option<&DeviceKey>) -> Vec<Starting> {
        let keys: Vec<DeviceKey> = self
            .queue
            .iter()
            .filter(|k| only.is_none_or(|o| o == *k))
            .cloned()
            .collect();
        keys.iter().filter_map(|k| self.take_starting(k)).collect()
    }

    /// The creation of `key` failed: the device is a stand-in that says why.
    pub(crate) fn fail_creation(&mut self, key: &DeviceKey, reason: String) {
        self.queue.retain(|k| k != key);
        self.slot_mut(key).state = Some(SlotState::StandIn {
            why: StandInWhy::Failed(reason),
        });
    }

    /// SKIP: the queued device `key` leaves the queue and stays a stand-in (nothing queues it
    /// again until RELOAD). A creation that was started must be taken first.
    pub(crate) fn skip(&mut self, key: &DeviceKey) {
        self.queue.retain(|k| k != key);
        self.slot_mut(key).state = Some(SlotState::StandIn {
            why: StandInWhy::Skipped,
        });
    }

    /// A skip belonged to a plugin that is no longer behind the device.
    pub(crate) fn clear_skip(&mut self, key: &DeviceKey) {
        if self.is_skipped(key) {
            self.slot_mut(key).state = None;
            self.tidy(key);
        }
    }

    /// A failure is over: a stand-in forgets why, a live instance forgets its fault.
    pub(crate) fn clear_failure(&mut self, key: &DeviceKey) {
        let Some(slot) = self.slots.get_mut(key) else {
            return;
        };
        match &mut slot.state {
            Some(SlotState::StandIn {
                why: StandInWhy::Failed(_),
            }) => slot.state = None,
            Some(SlotState::Live { fault, .. }) => *fault = None,
            _ => {}
        }
        self.tidy(key);
    }

    // ------------------------------------------------------------------ instances

    /// The instance `id` of `key` exists (`info` is what it runs, `built` the descriptor of its
    /// device, `restore_error` why its saved state did not restore, if it did not: the state is
    /// then never captured over).
    pub(crate) fn attach(
        &mut self,
        key: &DeviceKey,
        id: InstanceId,
        built: &'static DeviceDescriptor,
        info: InUsePlugin,
        now: f64,
        restore_error: Option<String>,
    ) {
        self.dequeue(key);
        if let Some(old) = self.instance_of(key) {
            self.owners.remove(&old);
        }
        self.owners.insert(id, key.clone());
        self.loaded.insert(id, info);
        let slot = self.slot_mut(key);
        slot.no_capture |= restore_error.is_some();
        slot.state = Some(SlotState::Live {
            instance: id,
            built,
            ready_at: now,
            offline: false,
            fault: restore_error,
        });
    }

    /// The instance of `key` is let go (its device is built again or removed): a fault it carried
    /// stays as the reason of the stand-in. The instance is destroyed later, by the manager.
    /// Returns the instance, if the device held one.
    pub(crate) fn release(&mut self, key: &DeviceKey) -> Option<InstanceId> {
        let slot = self.slots.get_mut(key)?;
        let id = slot.instance()?;
        slot.state = PluginSlot::after_instance(slot.state.take());
        self.owners.remove(&id);
        self.tidy(key);
        Some(id)
    }

    /// The device `key` left the document: nothing about it is kept.
    pub(crate) fn forget(&mut self, key: &DeviceKey) {
        if let Some(id) = self.instance_of(key) {
            self.owners.remove(&id);
        }
        self.queue.retain(|k| k != key);
        self.slots.remove(key);
    }

    /// A new document replaces the project: every state and every fact about a device is dropped,
    /// except the reload history (which only RELOAD or the device's removal give back). The
    /// creation queue must be emptied first.
    pub(crate) fn discard_all(&mut self) {
        self.owners.clear();
        let keys: Vec<DeviceKey> = self.slots.keys().cloned().collect();
        for key in keys {
            if let Some(slot) = self.slots.get_mut(&key) {
                slot.state = None;
                slot.no_capture = false;
                slot.load_anyway = false;
            }
            self.tidy(&key);
        }
    }

    /// The manager destroyed the instance `id`. A device that still listed it is a stand-in
    /// again (what a fault said stays its reason).
    pub(crate) fn destroyed(&mut self, id: InstanceId) -> Destroyed {
        let ended_well = !self.bad.remove(&id);
        let info = self.loaded.remove(&id);
        if let Some(key) = self.owners.remove(&id) {
            if let Some(slot) = self.slots.get_mut(&key) {
                slot.state = PluginSlot::after_instance(slot.state.take());
            }
            self.tidy(&key);
        }
        Destroyed { ended_well, info }
    }

    /// The end of the instance `id` is not a success.
    pub(crate) fn mark_bad(&mut self, id: InstanceId) {
        self.bad.insert(id);
    }

    /// The live instance `id` failed (an error status, a restart that failed) and still runs:
    /// the device carries the reason. Returns the device. A dead instance keeps its crash as it
    /// is.
    pub(crate) fn faulted(&mut self, id: InstanceId, reason: String) -> Option<DeviceKey> {
        self.bad.insert(id);
        let key = self.owners.get(&id)?.clone();
        if let Some(SlotState::Live { fault, .. }) = self.state_mut(&key) {
            *fault = Some(reason);
        }
        Some(key)
    }

    /// Puts a fault on the live instance of `key` (a restore or a reload that failed). False when
    /// the device holds no live instance.
    pub(crate) fn set_fault(&mut self, key: &DeviceKey, reason: String) -> bool {
        match self.state_mut(key) {
            Some(SlotState::Live { fault, .. }) => {
                *fault = Some(reason);
                true
            }
            _ => false,
        }
    }

    /// The process of the instance `id` ended: the device is CRASHED with `reason` (a fault it
    /// carried is replaced by the crash). Returns the device and how long (frame clock) the
    /// instance ran, when it was live.
    pub(crate) fn crashed(
        &mut self,
        id: InstanceId,
        reason: String,
        now: f64,
    ) -> Option<(DeviceKey, Option<f64>)> {
        let key = self.owners.get(&id)?.clone();
        let state = self.state_mut(&key)?;
        let (built, ran_for) = match state {
            SlotState::Live {
                built, ready_at, ..
            } => (*built, Some(now - *ready_at)),
            SlotState::Crashed { built, .. } => (*built, None),
            _ => return None,
        };
        *state = SlotState::Crashed {
            instance: id,
            built,
            reason,
        };
        Some((key, ran_for))
    }

    // ------------------------------------------------------------------ parking

    /// The instance of `key` lives parked: its device is a stand-in until an engine takes it.
    pub(crate) fn park(&mut self, key: &DeviceKey) {
        if let Some(SlotState::Live { offline, .. }) = self.state_mut(key) {
            *offline = true;
        }
    }

    /// [`Self::park`] for an instance whose device is built again for a new layout.
    pub(crate) fn park_as(&mut self, key: &DeviceKey, shape: &'static DeviceDescriptor) {
        if let Some(SlotState::Live { offline, built, .. }) = self.state_mut(key) {
            *offline = true;
            *built = shape;
        }
    }

    /// The parked instance of `key` is not parked any more. True when it was.
    pub(crate) fn unpark(&mut self, key: &DeviceKey) -> bool {
        match self.state_mut(key) {
            Some(SlotState::Live { offline, .. }) if *offline => {
                *offline = false;
                true
            }
            _ => false,
        }
    }

    /// The parked instance of `key` got a device again, built with `descriptor`.
    pub(crate) fn reattached(&mut self, key: &DeviceKey, descriptor: &'static DeviceDescriptor) {
        if let Some(SlotState::Live { offline, built, .. }) = self.state_mut(key) {
            *offline = false;
            *built = descriptor;
        }
    }

    /// The parked instance of `key` could not get a device again: it is not parked and carries
    /// the reason.
    pub(crate) fn reattach_failed(&mut self, key: &DeviceKey, reason: String) {
        if let Some(SlotState::Live { offline, fault, .. }) = self.state_mut(key) {
            *offline = false;
            *fault = Some(reason);
        }
    }

    // ------------------------------------------------------------------ facts and rules

    /// Sets or clears the mark that the saved state of `key` must not be captured over.
    pub(crate) fn set_no_capture(&mut self, key: &DeviceKey, on: bool) {
        if on {
            self.slot_mut(key).no_capture = true;
        } else if let Some(slot) = self.slots.get_mut(key) {
            slot.no_capture = false;
            self.tidy(key);
        }
    }

    /// The user pressed RELOAD: the automatic reloads count from the start again, and a
    /// quarantined plugin loads anyway.
    pub(crate) fn user_reload(&mut self, key: &DeviceKey) {
        let slot = self.slot_mut(key);
        slot.hang_reloads = 0;
        slot.crash_reload_at = None;
        slot.load_anyway = true;
    }

    /// A plugin process the hang guard ended: reload it from its last state, [`MAX_AUTO_RELOADS`]
    /// times in a row.
    pub(crate) fn hang_reload(&mut self, key: &DeviceKey) -> SlotEffect {
        let slot = self.slot_mut(key);
        if slot.hang_reloads >= MAX_AUTO_RELOADS {
            return SlotEffect::ReloadRefused(Refusal::HungAgain);
        }
        slot.hang_reloads += 1;
        SlotEffect::Reload
    }

    /// A plugin process crashed by itself: reload it once. Not when the plugin is quarantined, not
    /// when it ran for less than [`CRASH_RELOAD_MIN_ALIVE_SECS`] (`ran_for`), not when it was
    /// reloaded this way less than [`CRASH_RELOAD_WINDOW_SECS`] before `now`, and not while an
    /// export or a bounce renders. A reload is counted: the next crash within the window is
    /// refused until RELOAD gives the allowance back.
    pub(crate) fn crash_reload(
        &mut self,
        key: &DeviceKey,
        ran_for: Option<f64>,
        now: f64,
        quarantined: bool,
        rendering: bool,
    ) -> SlotEffect {
        if quarantined {
            return SlotEffect::ReloadRefused(Refusal::Quarantined);
        }
        if ran_for.is_none_or(|secs| secs < CRASH_RELOAD_MIN_ALIVE_SECS) {
            return SlotEffect::ReloadRefused(Refusal::RanTooShort);
        }
        if self
            .slots
            .get(key)
            .and_then(|s| s.crash_reload_at)
            .is_some_and(|at| now - at < CRASH_RELOAD_WINDOW_SECS)
        {
            return SlotEffect::ReloadRefused(Refusal::CrashedAgain);
        }
        if rendering {
            return SlotEffect::ReloadRefused(Refusal::Rendering);
        }
        self.slot_mut(key).crash_reload_at = Some(now);
        SlotEffect::Reload
    }

    // ------------------------------------------------------------------ checks

    /// Checks what must hold after every transition: the queue holds exactly the queued and
    /// starting devices (each once), the owners are exactly the live and crashed instances, and
    /// no slot is empty.
    #[cfg(test)]
    pub(crate) fn check_invariants(&self) {
        let mut queued: Vec<&DeviceKey> = self
            .slots
            .iter()
            .filter(|(_, s)| s.is_pending())
            .map(|(k, _)| k)
            .collect();
        let mut in_queue: Vec<&DeviceKey> = self.queue.iter().collect();
        queued.sort();
        in_queue.sort();
        assert_eq!(in_queue, queued, "the queue and the queued slots differ");
        let mut unique = in_queue.clone();
        unique.dedup();
        assert_eq!(unique.len(), in_queue.len(), "a key is queued twice");
        let from_slots: BTreeMap<InstanceId, &DeviceKey> =
            self.instances().map(|(k, id)| (id, k)).collect();
        let from_owners: BTreeMap<InstanceId, &DeviceKey> =
            self.owners.iter().map(|(id, k)| (*id, k)).collect();
        assert_eq!(
            from_slots, from_owners,
            "the owners and the instances differ"
        );
        for (key, slot) in &self.slots {
            assert!(!slot.is_empty(), "{key} has an empty slot");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_device_sdk::{Channels, PluginFormat, PluginKindHint, PluginLayout, RunMode};
    use atomik_plugin_host::{
        InstantiateRequest, NullBackend, NullBehavior, NullPlugin, PluginManager, mark_main_thread,
    };
    use std::path::PathBuf;

    fn key(k: &str) -> DeviceKey {
        DeviceKey(k.to_string())
    }

    fn plugin_ref() -> PluginRef {
        PluginRef {
            format: PluginFormat::Clap,
            id: "null.fx".to_string(),
        }
    }

    fn info() -> InUsePlugin {
        InUsePlugin {
            plugin: plugin_ref(),
            path: PathBuf::from("null.clap"),
        }
    }

    fn built() -> &'static DeviceDescriptor {
        &atomik_devices::bus::DESCRIPTOR
    }

    fn other_shape() -> &'static DeviceDescriptor {
        &atomik_devices::arpeggiator::DESCRIPTOR
    }

    /// A creation ticket from a manager over the null backend (the only way to make one).
    fn starting() -> Starting {
        mark_main_thread();
        let layout = PluginLayout {
            name: "Null".to_string(),
            vendor: "Test".to_string(),
            version: "1".to_string(),
            kind_hint: PluginKindHint::Effect,
            main_in: Some(Channels::Stereo),
            main_out: Some(Channels::Stereo),
            sidechain: false,
            notes_in: false,
            notes_out: false,
            aux_out: 0,
            params: Vec::new(),
        };
        let backend = NullBackend::new().with_plugin(NullPlugin {
            path: PathBuf::from("null.clap"),
            plugin: plugin_ref(),
            layout,
            behavior: NullBehavior::Gain(0.5),
            latency: 0,
        });
        let mut manager = PluginManager::new();
        manager.add_backend(Box::new(backend));
        #[allow(
            clippy::disallowed_methods,
            reason = "a test value; the slot only stores it"
        )]
        let began = std::time::Instant::now();
        let ticket = manager
            .begin_create(&InstantiateRequest {
                plugin: plugin_ref(),
                state: None,
                sample_rate: 48_000.0,
                mode: RunMode::Realtime,
                pinned: false,
                powered: true,
            })
            .expect("the null plugin starts");
        Starting {
            ticket,
            plugin: plugin_ref(),
            began,
            spawn: std::time::Duration::ZERO,
        }
    }

    /// The panel of `key` with an engine running (`waiting` off) and nothing the host adds.
    fn status(slots: &PluginSlots, key: &DeviceKey, waiting: Option<&str>) -> SlotStatus {
        slots.status(
            key,
            &StatusInputs {
                waiting: waiting.map(str::to_string),
                has_editor: &|_| true,
                not_responding: &|_| None,
                state_too_large: None,
            },
        )
    }

    /// A slot set with `a` live as instance 1 since time 0.
    fn live(a: &DeviceKey) -> PluginSlots {
        let mut slots = PluginSlots::new();
        assert!(slots.queue(a));
        slots.attach(a, InstanceId(1), built(), info(), 0.0, None);
        slots.check_invariants();
        slots
    }

    #[test]
    fn devices_attach_in_the_order_they_were_queued() {
        let (a, b, c) = (key("a"), key("b"), key("c"));
        let mut slots = PluginSlots::new();
        for k in [&a, &b, &c] {
            assert!(slots.queue(k));
            slots.check_invariants();
        }
        assert!(!slots.queue(&b), "a queued device is not queued twice");
        assert_eq!(
            slots.pending(),
            &VecDeque::from([a.clone(), b.clone(), c.clone()])
        );
        // The second one is leaving the queue: the others keep their places.
        slots.dequeue(&b);
        slots.check_invariants();
        assert_eq!(slots.pending(), &VecDeque::from([a.clone(), c.clone()]));
        assert!(!slots.is_pending(&b));
        // A device queued again goes to the back.
        assert!(slots.queue(&b));
        assert_eq!(slots.pending(), &VecDeque::from([a, c, b]));
        slots.check_invariants();
    }

    #[test]
    fn a_creation_that_started_is_taken_back_to_the_queue() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        slots.queue(&a);
        slots.begin_starting(&a, starting());
        slots.check_invariants();
        assert!(slots.ticket_of(&a).is_some());
        assert_eq!(slots.starting_count(), 1);
        assert!(slots.is_pending(&a), "a starting device is still pending");
        let taken = slots.take_starting(&a).expect("it was starting");
        assert_eq!(taken.plugin, plugin_ref());
        assert!(slots.take_starting(&a).is_none());
        assert_eq!(slots.starting_count(), 0);
        assert!(slots.is_pending(&a), "it is queued again");
        slots.check_invariants();
        // A device that is not loading yet has nothing to take.
        let b = key("b");
        slots.queue(&b);
        slots.begin_starting(&a, starting());
        assert_eq!(slots.take_all_starting(Some(&b)).len(), 0);
        assert_eq!(slots.take_all_starting(None).len(), 1);
        slots.check_invariants();
    }

    #[test]
    fn a_device_goes_live_and_its_instance_is_found_both_ways() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        slots.queue(&a);
        slots.begin_starting(&a, starting());
        slots.take_starting(&a);
        slots.dequeue(&a);
        slots.check_invariants();
        slots.attach(&a, InstanceId(7), built(), info(), 3.0, None);
        slots.check_invariants();
        assert_eq!(slots.instance_of(&a), Some(InstanceId(7)));
        assert_eq!(slots.owner_of(InstanceId(7)), Some(&a));
        assert_eq!(slots.in_use(InstanceId(7)), Some(&info()));
        assert!(slots.has_instances());
        assert!(slots.pending().is_empty());
        assert!(std::ptr::eq(slots.built(&a).expect("built"), built()));
        assert!(!slots.queue(&a), "a live device is not queued");
        let SlotStatus::Settled(shown) = status(&slots, &a, None) else {
            panic!("a live device settles its own status");
        };
        assert!(shown.has_editor);
        assert!(shown.failed.is_none() && shown.crashed.is_none() && !shown.loading);
    }

    #[test]
    fn a_creation_that_failed_leaves_a_stand_in_that_says_why() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        slots.queue(&a);
        slots.fail_creation(&a, "no such file".to_string());
        slots.check_invariants();
        assert!(slots.pending().is_empty());
        assert_eq!(slots.failure(&a), Some("no such file"));
        assert_eq!(
            status(&slots, &a, None),
            SlotStatus::Catalog {
                failed: Some("no such file".to_string())
            }
        );
        // Queuing it again (RELOAD) forgets the failure.
        assert!(slots.queue(&a));
        assert_eq!(slots.failure(&a), None);
        slots.check_invariants();
        // A failure is also cleared by itself.
        slots.fail_creation(&a, "again".to_string());
        slots.clear_failure(&a);
        assert_eq!(slots.failure(&a), None);
        slots.check_invariants();
    }

    #[test]
    fn a_skipped_device_stays_a_stand_in_until_it_is_asked_for_again() {
        let (a, b) = (key("a"), key("b"));
        let mut slots = PluginSlots::new();
        slots.queue(&a);
        slots.queue(&b);
        slots.begin_starting(&a, starting());
        // The creation is taken back before the device is skipped, as the app core does.
        assert_eq!(slots.take_all_starting(Some(&a)).len(), 1);
        slots.skip(&a);
        slots.check_invariants();
        assert!(slots.is_skipped(&a));
        assert!(!slots.is_pending(&a));
        assert_eq!(slots.pending(), &VecDeque::from([b.clone()]));
        let SlotStatus::Settled(shown) = status(&slots, &a, None) else {
            panic!("a skipped device settles its own status");
        };
        assert!(shown.skipped && !shown.loading && shown.missing.is_none());
        slots.clear_skip(&a);
        slots.check_invariants();
        assert!(!slots.is_skipped(&a));
        assert_eq!(
            status(&slots, &a, None),
            SlotStatus::Catalog { failed: None }
        );
    }

    #[test]
    fn a_live_device_carries_a_fault_and_still_runs() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        slots.queue(&a);
        slots.attach(
            &a,
            InstanceId(1),
            built(),
            info(),
            0.0,
            Some("its saved state could not be restored: bad".to_string()),
        );
        slots.check_invariants();
        assert!(
            slots.no_capture(&a),
            "a state that did not restore is not captured over"
        );
        assert_eq!(
            slots.failure(&a),
            Some("its saved state could not be restored: bad")
        );
        let SlotStatus::Settled(shown) = status(&slots, &a, None) else {
            panic!("settled");
        };
        assert!(shown.failed.is_some(), "the panel shows the fault");
        assert!(shown.has_editor, "next to the live device");
        // A reload clears the fault, the fact stays until it is cleared too.
        slots.clear_failure(&a);
        assert_eq!(slots.failure(&a), None);
        assert!(slots.no_capture(&a));
        slots.set_no_capture(&a, false);
        assert!(!slots.no_capture(&a));
        // A failed event puts a fault on it, and its end is not a success.
        assert_eq!(
            slots.faulted(InstanceId(1), "nan".to_string()),
            Some(a.clone())
        );
        assert_eq!(slots.failure(&a), Some("nan"));
        assert!(slots.set_fault(&a, "restore failed".to_string()));
        assert_eq!(slots.failure(&a), Some("restore failed"));
        assert!(!slots.set_fault(&key("nobody"), "x".to_string()));
        let gone = slots.destroyed(InstanceId(1));
        assert!(!gone.ended_well);
        slots.check_invariants();
    }

    #[test]
    fn a_crash_is_reloaded_once_and_the_dead_instance_stays_until_destroyed() {
        let a = key("a");
        let mut slots = live(&a);
        let (who, ran_for) = slots
            .crashed(InstanceId(1), "exit code 3".to_string(), 60.0)
            .expect("the instance is a device's");
        slots.check_invariants();
        assert_eq!(who, a);
        assert_eq!(ran_for, Some(60.0));
        assert_eq!(slots.crash(&a), Some("exit code 3"));
        assert_eq!(
            slots.instance_of(&a),
            Some(InstanceId(1)),
            "the dead instance stays"
        );
        assert!(slots.built(&a).is_some());
        let SlotStatus::Settled(shown) = status(&slots, &a, None) else {
            panic!("settled");
        };
        assert_eq!(shown.crashed.as_deref(), Some("exit code 3"));
        assert_eq!(
            slots.crash_reload(&a, ran_for, 60.0, false, false),
            SlotEffect::Reload
        );
        // The reload lets the dead instance go and queues a new one.
        slots.mark_bad(InstanceId(1));
        assert_eq!(slots.release(&a), Some(InstanceId(1)));
        slots.check_invariants();
        assert_eq!(slots.crash(&a), None, "the crash is over with its instance");
        assert!(slots.queue(&a));
        slots.attach(&a, InstanceId(2), built(), info(), 61.0, None);
        slots.check_invariants();
        // The old instance is destroyed later: it takes nothing from the new one.
        let gone = slots.destroyed(InstanceId(1));
        assert!(!gone.ended_well);
        assert_eq!(gone.info, Some(info()));
        assert_eq!(slots.instance_of(&a), Some(InstanceId(2)));
        slots.check_invariants();
    }

    #[test]
    fn a_second_crash_within_the_window_is_not_answered() {
        let a = key("a");
        let mut slots = live(&a);
        assert_eq!(
            slots.crash_reload(&a, Some(100.0), 100.0, false, false),
            SlotEffect::Reload
        );
        let just_inside = 100.0 + CRASH_RELOAD_WINDOW_SECS - 1.0;
        assert_eq!(
            slots.crash_reload(&a, Some(100.0), just_inside, false, false),
            SlotEffect::ReloadRefused(Refusal::CrashedAgain)
        );
        // A refusal gives nothing back: the window still counts from the reload.
        let after = 100.0 + CRASH_RELOAD_WINDOW_SECS;
        assert_eq!(
            slots.crash_reload(&a, Some(100.0), after, false, false),
            SlotEffect::Reload
        );
        // RELOAD gives the allowance back.
        slots.user_reload(&a);
        assert!(slots.load_anyway(&a));
        assert_eq!(
            slots.crash_reload(&a, Some(100.0), after + 1.0, false, false),
            SlotEffect::Reload
        );
        slots.check_invariants();
    }

    #[test]
    fn a_crash_is_not_reloaded_when_it_would_only_repeat() {
        let a = key("a");
        let mut slots = live(&a);
        assert_eq!(
            slots.crash_reload(&a, Some(1.0), 5.0, true, true),
            SlotEffect::ReloadRefused(Refusal::Quarantined),
            "quarantine is asked first"
        );
        assert_eq!(
            slots.crash_reload(
                &a,
                Some(CRASH_RELOAD_MIN_ALIVE_SECS - 0.1),
                5.0,
                false,
                true
            ),
            SlotEffect::ReloadRefused(Refusal::RanTooShort)
        );
        assert_eq!(
            slots.crash_reload(&a, None, 5.0, false, true),
            SlotEffect::ReloadRefused(Refusal::RanTooShort),
            "an instance that never became ready did not run"
        );
        assert_eq!(
            slots.crash_reload(&a, Some(CRASH_RELOAD_MIN_ALIVE_SECS), 5.0, false, true),
            SlotEffect::ReloadRefused(Refusal::Rendering)
        );
        // None of the refusals counted as a reload.
        assert_eq!(
            slots.crash_reload(&a, Some(CRASH_RELOAD_MIN_ALIVE_SECS), 6.0, false, false),
            SlotEffect::Reload
        );
    }

    #[test]
    fn a_hung_plugin_is_reloaded_a_few_times_in_a_row() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        for _ in 0..MAX_AUTO_RELOADS {
            assert_eq!(slots.hang_reload(&a), SlotEffect::Reload);
        }
        assert_eq!(
            slots.hang_reload(&a),
            SlotEffect::ReloadRefused(Refusal::HungAgain)
        );
        assert_eq!(
            slots.hang_reload(&a),
            SlotEffect::ReloadRefused(Refusal::HungAgain)
        );
        // Other devices have their own count, and RELOAD starts this one over.
        assert_eq!(slots.hang_reload(&key("b")), SlotEffect::Reload);
        slots.user_reload(&a);
        assert_eq!(slots.hang_reload(&a), SlotEffect::Reload);
        slots.check_invariants();
    }

    #[test]
    fn a_device_destroyed_while_listed_is_a_stand_in_again() {
        let (a, b) = (key("a"), key("b"));
        let mut slots = live(&a);
        slots.queue(&b);
        slots.attach(&b, InstanceId(2), built(), info(), 0.0, None);
        slots.faulted(InstanceId(2), "error status".to_string());
        // Without a fault nothing is left to say: the catalog decides what the stand-in shows.
        let gone = slots.destroyed(InstanceId(1));
        slots.check_invariants();
        assert!(gone.ended_well);
        assert_eq!(gone.info, Some(info()));
        assert_eq!(slots.instance_of(&a), None);
        assert_eq!(slots.owner_of(InstanceId(1)), None);
        assert_eq!(
            status(&slots, &a, None),
            SlotStatus::Catalog { failed: None }
        );
        // What a fault said stays the reason of the stand-in.
        let gone = slots.destroyed(InstanceId(2));
        slots.check_invariants();
        assert!(!gone.ended_well);
        assert_eq!(slots.failure(&b), Some("error status"));
        assert_eq!(
            status(&slots, &b, None),
            SlotStatus::Catalog {
                failed: Some("error status".to_string())
            }
        );
        assert!(!slots.has_instances());
        // An instance nobody holds any more is destroyed without a trace.
        let gone = slots.destroyed(InstanceId(9));
        assert!(gone.ended_well && gone.info.is_none());
    }

    #[test]
    fn letting_an_instance_go_keeps_a_fault_but_not_a_crash() {
        let (a, b) = (key("a"), key("b"));
        let mut slots = live(&a);
        slots.queue(&b);
        slots.attach(&b, InstanceId(2), built(), info(), 0.0, None);
        slots.faulted(InstanceId(1), "restart failed".to_string());
        slots.crashed(InstanceId(2), "gone".to_string(), 1.0);
        assert_eq!(slots.release(&a), Some(InstanceId(1)));
        assert_eq!(slots.release(&b), Some(InstanceId(2)));
        slots.check_invariants();
        assert_eq!(slots.failure(&a), Some("restart failed"));
        assert_eq!(slots.crash(&b), None);
        assert_eq!(
            slots.release(&a),
            None,
            "a stand-in has no instance to let go"
        );
        assert!(!slots.has_instances());
    }

    #[test]
    fn a_parked_instance_waits_for_an_engine() {
        let a = key("a");
        let mut slots = live(&a);
        slots.park(&a);
        assert!(slots.is_offline(&a));
        assert_eq!(slots.offline_keys(), vec![a.clone()]);
        assert_eq!(slots.offline_count(), 1);
        let SlotStatus::Settled(shown) = status(&slots, &a, None) else {
            panic!("settled");
        };
        assert!(
            shown.loading,
            "with an engine the device is about to be given its plugin"
        );
        let SlotStatus::Settled(shown) = status(&slots, &a, Some("audio is off")) else {
            panic!("settled");
        };
        assert!(!shown.loading);
        assert_eq!(shown.waiting.as_deref(), Some("audio is off"));
        slots.reattached(&a, other_shape());
        assert!(!slots.is_offline(&a));
        assert!(std::ptr::eq(slots.built(&a).expect("built"), other_shape()));
        slots.park_as(&a, built());
        assert!(slots.is_offline(&a));
        assert!(std::ptr::eq(slots.built(&a).expect("built"), built()));
        assert!(slots.unpark(&a));
        assert!(!slots.unpark(&a));
        slots.park(&a);
        slots.reattach_failed(&a, "not parked".to_string());
        assert!(!slots.is_offline(&a));
        assert_eq!(slots.failure(&a), Some("not parked"));
        slots.check_invariants();
    }

    #[test]
    fn an_engine_restart_empties_the_queue_and_a_new_document_empties_the_rest() {
        let (a, b, c) = (key("a"), key("b"), key("c"));
        let mut slots = live(&a);
        slots.queue(&b);
        slots.begin_starting(&b, starting());
        slots.queue(&c);
        slots.take_all_starting(None);
        slots.clear_pending();
        slots.check_invariants();
        assert!(slots.pending().is_empty());
        assert_eq!(
            slots.instance_of(&a),
            Some(InstanceId(1)),
            "a live device stays"
        );
        // A new document: the states and the marks go, the reload history stays.
        slots.user_reload(&a);
        slots.set_no_capture(&a, true);
        slots.discard_all();
        slots.check_invariants();
        assert!(!slots.has_instances());
        assert!(!slots.load_anyway(&a) && !slots.no_capture(&a));
        assert_eq!(slots.hang_reload(&a), SlotEffect::Reload);
        assert_eq!(slots.slots.len(), 1, "only the history is kept");
    }

    #[test]
    fn a_removed_device_leaves_nothing_behind() {
        let (a, b) = (key("a"), key("b"));
        let mut slots = live(&a);
        slots.queue(&b);
        slots.user_reload(&a);
        slots.forget(&a);
        slots.forget(&b);
        slots.check_invariants();
        assert!(slots.slots.is_empty());
        assert!(slots.pending().is_empty());
        assert!(!slots.has_instances());
        assert_eq!(slots.hang_reload(&a), SlotEffect::Reload);
        slots.forget(&a);
        slots.check_invariants();
    }

    #[test]
    fn a_stand_in_nobody_loads_has_no_slot_and_the_catalog_decides() {
        let a = key("a");
        let mut slots = PluginSlots::new();
        assert_eq!(
            status(&slots, &a, None),
            SlotStatus::Catalog { failed: None }
        );
        // A queued device is LOADING, whatever the engine does.
        slots.queue(&a);
        let SlotStatus::Settled(shown) = status(&slots, &a, Some("audio is off")) else {
            panic!("settled");
        };
        assert!(shown.loading && shown.waiting.is_none());
        // A device that was queued and dropped again is no slot at all.
        slots.dequeue(&a);
        slots.check_invariants();
        assert!(slots.slots.is_empty());
    }
}
