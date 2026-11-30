//! Shared helpers of the end-to-end tests: the strict ARA test plugin loaded as a VST3 library
//! in the test process, a document over it, the graph the tests build and the polling that waits
//! for the plug-in's own threads.
#![allow(dead_code)] // Justification: each test binary uses a different subset of the helpers.

#[path = "../../../plugin-vst3/tests/support/ara_host.rs"]
pub mod ara_host;

use ara_host::Module;
use atomik_ara_api::{ARAFactory, vst3 as ids};
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_plugin_ara::*;
use atomik_plugin_host::testing::vst3_test_plugin;
use atomik_plugin_host::{
    AraBinding, AraRoles, HostHandle, InstanceId, InstantiateOptions, ManagerEnd, PluginBackend,
    PluginInstance, mark_main_thread, plugin_channel,
};
use atomik_plugin_vst3::Vst3Backend;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const ARA: &str = "atomik-test-vst3-ara";
pub const ARA_BAD: &str = "atomik-test-vst3-ara-bad";
pub const RATE: u32 = 48_000;

/// The library keeps process-wide records: the tests of this file take turns.
pub static SERIAL: Mutex<()> = Mutex::new(());
pub static NEXT: AtomicU64 = AtomicU64::new(9_000);

pub fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The first plugin of the ARA library.
pub fn ara_plugin() -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: format!(
            "{:08x}{:08x}{:08x}{:08x}",
            0xA70F_1C10u32, 0x4A5B_4C01u32, 0x8D2E_1F00u32, 1
        ),
    }
}

/// A library scanned by a backend of its own and loaded a second time, to read its strict
/// plug-in's records.
pub struct Rig {
    pub backend: Vst3Backend,
    pub module: Module,
}

impl Rig {
    pub fn open(package: &str) -> Self {
        mark_main_thread();
        let path = vst3_test_plugin(package).expect("the test plugin builds");
        let backend = Vst3Backend::new();
        backend.scan_file(&path).expect("the library scans");
        let module = Module::open_path(&path);
        assert_eq!(module.violations(), 0, "a clean start");
        Self { backend, module }
    }

    /// The `ARAFactory` of the ARA class named `name`.
    pub fn factory(&self, name: &str) -> *const ARAFactory {
        let index = self
            .module
            .classes()
            .iter()
            .position(|c| c.1 == ids::MAIN_FACTORY_CLASS && c.2 == name)
            .expect("an ARA class of that name");
        self.module.ara_factory(index)
    }

    pub fn assert_clean(&self) {
        assert_eq!(
            self.module.violations(),
            0,
            "the plug-in found something wrong with the host"
        );
        assert_eq!(
            take_asserts(),
            vec![],
            "the host's assert function was called"
        );
    }
}

/// Creates an instance bound to a document; the channel end that keeps it alive comes back.
pub fn instance(
    rig: &Rig,
    doc: &DocumentController,
    assigned: AraRoles,
) -> (Box<dyn PluginInstance>, ManagerEnd, BindGuard) {
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let (_device_end, manager) = plugin_channel(InstanceId(n));
    // The guard is taken before the instance exists and dropped after it is gone.
    let guard = doc.bind_guard();
    let options = InstantiateOptions {
        ara: Some(AraBinding {
            document: doc.id(),
            known: AraRoles::ALL,
            assigned,
        }),
    };
    let instance = rig
        .backend
        .instantiate_with(&ara_plugin(), HostHandle::new(manager.messenger()), options)
        .expect("an instance bound to the document");
    (instance, manager, guard)
}

pub fn ramp(frames: usize, channels: usize) -> Vec<Vec<f32>> {
    (0..channels)
        .map(|c| {
            (0..frames)
                .map(|i| ((i * 7 + c) % 1000) as f32 / 1000.0)
                .collect()
        })
        .collect()
}

pub fn source(n: u64, frames: u64, channels: u16) -> SourceSpec {
    SourceSpec {
        persistent: format!("src-{n}"),
        name: format!("Source {n}"),
        path: PathBuf::from(format!("source-{n}.wav")),
        frames,
        rate: RATE,
        channels,
        dormant: false,
    }
}

pub fn modification(source: u64, n: u64) -> ModificationSpec {
    ModificationSpec {
        source: SourceId(source),
        persistent: format!("mod-{n}"),
        name: format!("Edit {n}"),
        clone_of: None,
        dormant: false,
    }
}

pub fn region(modification: u64, sequence: u64, start: u64, frames: u64) -> RegionSpec {
    RegionSpec {
        modification: ModificationId(modification),
        sequence: SequenceId(sequence),
        mod_start: start,
        frames,
        play_start: start + 480,
        name: format!("Region on {modification}"),
        color: None,
    }
}

pub fn sequence(n: u64) -> SequenceSpec {
    SequenceSpec {
        name: format!("Track {n}"),
        order: n as i32,
        color: Some([200, 100, 50]),
    }
}

/// The graph of most steps: one context, two tracks, a stereo and a mono source, an edit on each
/// and a copy of the first, and three regions.
pub fn base() -> GraphSpec {
    let mut g = GraphSpec {
        name: "Song".into(),
        context: Some(ContextSpec {
            name: "Song".into(),
            tempo: vec![
                TempoPoint {
                    frame: 0,
                    quarter: 0.0,
                },
                TempoPoint {
                    frame: 48_000,
                    quarter: 2.0,
                },
            ],
            bars: vec![BarPoint {
                quarter: 0.0,
                numerator: 4,
                denominator: 4,
            }],
        }),
        ..GraphSpec::default()
    };
    g.sequences.insert(SequenceId(1), sequence(1));
    g.sequences.insert(SequenceId(2), sequence(2));
    g.sources.insert(SourceId(1), source(1, 20_000, 2));
    g.sources.insert(SourceId(2), source(2, 12_000, 1));
    g.modifications
        .insert(ModificationId(1), modification(1, 1));
    g.modifications
        .insert(ModificationId(2), modification(2, 2));
    g.modifications.insert(
        ModificationId(3),
        ModificationSpec {
            clone_of: Some(ModificationId(1)),
            ..modification(1, 3)
        },
    );
    g.regions.insert(RegionId(1), region(1, 1, 0, 8_000));
    g.regions.insert(RegionId(2), region(3, 1, 8_000, 8_000));
    g.regions.insert(RegionId(3), region(2, 2, 0, 12_000));
    g
}

/// Polls the document until `done` holds for the events gathered so far; the bound is generous
/// (thirty seconds) because a loaded runner can be slow.
pub fn poll_until(
    doc: &mut DocumentController,
    what: &str,
    mut done: impl FnMut(&[AraEvent]) -> bool,
) -> Vec<AraEvent> {
    let mut all = Vec::new();
    for _ in 0..6_000 {
        all.extend(doc.poll().expect("the document polls"));
        if done(&all) {
            return all;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for {what}");
}

pub fn completed(events: &[AraEvent], source: u64) -> bool {
    events.iter().any(|e| {
        matches!(
            e,
            AraEvent::AnalysisProgress { source: s, state: AnalysisState::Completed } if s.0 == source
        )
    })
}

/// Sends the plan from what the document holds to `next`, switches access back on where the
/// cycle had to switch it off, and checks the graph the document holds is `next`.
pub fn go(doc: &mut DocumentController, next: &GraphSpec) -> ApplyOutcome {
    let ops = plan(doc.graph(), next);
    let outcome = doc.apply(&ops).unwrap_or_else(|e| panic!("{e}: {ops:?}"));
    for id in &outcome.access_off {
        doc.set_access(*id, true).expect("access back on");
    }
    assert_eq!(doc.graph(), &next.without_hints());
    outcome
}

pub fn open_document(
    rig: &Rig,
    name: &str,
    opener: Arc<MemoryOpener>,
) -> (Rc<AraHost>, DocumentController) {
    // SAFETY: the factory is the plug-in's static data, valid while the library the rig holds
    // is loaded, which outlives the host and the document.
    let host = unsafe { AraHost::open(rig.factory(name)) }.expect("the host opens");
    let doc = host
        .create_document(DocumentConfig {
            name: "Song".to_string(),
            rate: RATE,
            opener,
        })
        .expect("a document");
    (host, doc)
}

pub fn files() -> Arc<MemoryOpener> {
    let opener = Arc::new(MemoryOpener::new());
    opener.insert("source-1.wav", ramp(20_000, 2));
    opener.insert("source-2.wav", ramp(12_000, 1));
    opener.insert("source-3.wav", ramp(9_000, 2));
    opener.insert("source-1-long.wav", ramp(26_000, 2));
    opener
}
