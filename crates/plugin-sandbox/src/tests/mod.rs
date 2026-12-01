//! Unit tests of the private types over a fake child (and, for supervision, a real process).

mod background;
mod budget;
mod flush_ahead;
mod loading;
mod lost;
mod no_alloc;
mod notifications;
mod policy;
mod polled;
mod processor;
mod remote_ara;
mod rpc;
mod soft;
mod start;
mod stuck;
mod supervision;
mod watcher;

use crate::fake::{Fake, FakeOptions, start};
use crate::instance::RemoteInstance;
use atomik_device_sdk::RunMode;
use atomik_plugin_host::{ActivateConfig, BackendError, LOST, ManagerEnd, PluginMessage};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

/// A started instance with everything its tests look at.
pub(super) struct Rig {
    pub instance: RemoteInstance,
    pub fake: Fake,
    pub manager: ManagerEnd,
    pub live: Arc<AtomicUsize>,
}

pub(super) fn rig(options: FakeOptions) -> Rig {
    rig_with(options, crate::fake::test_timeouts())
}

/// A rig whose stall threshold is the app's own: for the tests that are about stall records (the
/// other rigs record none, whatever the machine's speed). Drain the records of the start (the
/// Hello may be slow on a loaded machine) before the call under test, and read the ones of that
/// call by name.
pub(super) fn rig_noting_stalls(options: FakeOptions) -> Rig {
    let mut timeouts = crate::fake::test_timeouts();
    timeouts.stall = crate::fake::STALL_TEST;
    rig_with(options, timeouts)
}

pub(super) fn rig_with(options: FakeOptions, timeouts: crate::link::Timeouts) -> Rig {
    let started = crate::fake::start_with(options, timeouts);
    Rig {
        instance: started
            .instance
            .map_err(|e| e.to_string())
            .expect("the fake greets"),
        fake: started.fake,
        manager: started.manager,
        live: started.live,
    }
}

/// Waits (polling) until `f` is true.
pub(super) fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..5_000 {
        if f() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("timed out waiting for {what}");
}

/// The next message of the plugin, waiting for the reader thread.
pub(super) fn next_message(m: &ManagerEnd) -> PluginMessage {
    let mut got = None;
    eventually("a plugin message", || {
        got = m.try_recv();
        got.is_some()
    });
    got.expect("a message")
}

pub(super) fn cfg(sample_rate: f64, mode: RunMode) -> ActivateConfig {
    ActivateConfig {
        sample_rate,
        frames: 64,
        mode,
    }
}

pub(super) fn lost_error() -> BackendError {
    BackendError::Failed(LOST.to_string())
}
