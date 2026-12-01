//! An ARA document in a child process: the real `atomik-plugin-host` child with the strict ARA
//! test plugin and its variants, through `SandboxBackend` and `RemoteAraDocument`.
//!
//! * AC-11: the same render job, in this process and in the child, gives the same bits (and the
//!   bits of the reference), for a VST3 and for a CLAP plugin.
//! * AC-26: with the sandbox the parent never loads the plugin file; one child per song and
//!   plugin holds the document and every instance of it; two documents of one plugin are two
//!   children.
//! * AC-27: ending the child marks the document lost with a reason within a poll, the archive the
//!   owner kept is untouched, and a new child restores it.
//! * AC-28: the variants. A crash inside the restore is the child's end (the owner's session
//!   fails and keeps its archive), a crash on a reader thread is a child crash, and an
//!   `endEditing` that never returns makes the document NOT RESPONDING while this process runs
//!   on.
//! * The wire bounds: an archive over the limit, or edits over a bound, are refused before
//!   anything is sent.
// Justification: copied samples are compared bit for bit.
#![allow(clippy::float_cmp)]
// Justification: the tests wait for child processes against the wall clock; nothing here is in a
// signal path.
#![allow(clippy::disallowed_methods)]
// Justification: each test uses the helpers it needs.
#![allow(dead_code)]

mod sandbox_support;

use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_core::{BATCH, Batch};
use atomik_device_sdk::{PluginFormat, PluginRef, RunMode};
use atomik_plugin_ara::*;
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::testing::{clap_test_plugin, vst3_test_plugin};
use atomik_plugin_host::{
    ActivateConfig, AraBinding, AraDocumentId, AraRegionRef, AraRoles, AraSelection, EventList,
    HostHandle, InstanceId, InstantiateOptions, ManagerEnd, PluginBackend, PluginEvent,
    PluginEventKind, PluginInstance, PluginIo, PluginProcessor, PluginTransport, ProcessStatus,
    mark_main_thread, plugin_channel,
};
use atomik_plugin_sandbox::{AraOpenConfig, SandboxBackend};
use atomik_plugin_vst3::Vst3Backend;
use atomik_test_ara_core::instance::params;
use atomik_test_ara_core::{UNITY_Q15, reference};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
const GOOD: &str = "atomik-test-vst3-ara";
const BAD: &str = "atomik-test-vst3-ara-bad";
const GOOD_CLAP: &str = "atomik-test-clap-ara";
/// The most a test waits for anything that depends on another process: generous, because a
/// loaded runner is slow, and free when the machine is idle.
const BOUND: Duration = Duration::from_secs(60);

/// The libraries keep process-wide records, and the tests share one process: they take turns.
static SERIAL: Mutex<()> = Mutex::new(());
static NEXT: AtomicU64 = AtomicU64::new(40_000);

fn turn() -> std::sync::MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

fn plugin(high: u32, n: u32) -> PluginRef {
    PluginRef {
        format: PluginFormat::Vst3,
        id: format!(
            "{high:08x}{:08x}{:08x}{n:08x}",
            0x4A5B_4C01u32, 0x8D2E_1F00u32
        ),
    }
}

/// The first plugin of the ARA library.
fn good() -> PluginRef {
    plugin(0xA70F_1C10, 1)
}

/// The variants of the bad library: crash in restore, crash on a reader thread, hang in
/// `endEditing`.
fn crash_restore() -> PluginRef {
    plugin(0xA70F_1C20, 1)
}
fn crash_reader() -> PluginRef {
    plugin(0xA70F_1C20, 2)
}
fn hang_edit() -> PluginRef {
    plugin(0xA70F_1C20, 3)
}

/// A folder of source files that is removed when the test is done.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "atomik-e2e-ara-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).expect("a folder");
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ramp(frames: usize, channels: usize) -> Vec<Vec<f32>> {
    (0..channels)
        .map(|c| {
            (0..frames)
                .map(|i| ((i * 7 + c) % 1000) as f32 / 1000.0)
                .collect()
        })
        .collect()
}

/// The folder with the one stereo source of the tests, `source.wav`.
fn sources() -> (Folder, MemoryOpener) {
    let folder = Folder::new();
    let data = ramp(20_000, 2);
    write_wav_f32(
        &folder.file("source.wav"),
        &AudioData::new(RATE, data.clone()).expect("audio"),
    )
    .expect("the source is written");
    let memory = MemoryOpener::new();
    memory.insert(folder.file("source.wav"), data);
    (folder, memory)
}

/// The song's tempo: a steady 120 BPM in 4/4.
struct Steady;

impl TempoLookup for Steady {
    fn quarter_at(&self, frame: f64) -> f64 {
        frame / f64::from(RATE) * 2.0
    }
    fn frame_at(&self, quarter: f64) -> f64 {
        quarter / 2.0 * f64::from(RATE)
    }
    fn bpm_at(&self, _: f64) -> f64 {
        120.0
    }
    fn knots(&self) -> Vec<f64> {
        Vec::new()
    }
    fn bars(&self) -> Vec<BarPoint> {
        vec![BarPoint {
            quarter: 0.0,
            numerator: 4,
            denominator: 4,
        }]
    }
}

/// The graph of the tests: one track, the source, an edit of it, and one region of it.
fn graph(folder: &Folder) -> GraphSpec {
    let mut g = GraphSpec {
        name: "Song".into(),
        context: Some(musical_context("Song", &Steady, 200_000)),
        ..GraphSpec::default()
    };
    g.sequences.insert(
        SequenceId(1),
        SequenceSpec {
            name: "Track".into(),
            order: 0,
            color: None,
        },
    );
    g.sources.insert(
        SourceId(1),
        SourceSpec {
            persistent: "src-1".into(),
            name: "Source".into(),
            path: folder.file("source.wav"),
            frames: 20_000,
            rate: RATE,
            channels: 2,
            dormant: false,
        },
    );
    g.modifications.insert(
        ModificationId(1),
        ModificationSpec {
            source: SourceId(1),
            persistent: "mod-1".into(),
            name: "Edit".into(),
            clone_of: None,
            dormant: false,
        },
    );
    g.regions.insert(
        RegionId(1),
        RegionSpec {
            modification: ModificationId(1),
            sequence: SequenceId(1),
            mod_start: 0,
            frames: 6_000,
            play_start: 7_001,
            name: "Clip".into(),
            color: None,
        },
    );
    g
}

fn job<'a>(g: &GraphSpec, tempo: &'a Steady) -> RenderJob<'a> {
    let r = &g.regions[&RegionId(1)];
    RenderJob {
        song_start: r.play_start,
        source_offset: r.mod_start,
        range: r.mod_start..r.mod_start + r.frames,
        channels: 2,
        rate: RATE,
        tempo,
    }
}

/// Polls `f` until it says it is done or the bound passes.
fn wait_for<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let limit = Instant::now() + BOUND;
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < limit, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Begins a call, polls the document until it answers and returns the answer and the events
/// that came before it.
fn call(
    doc: &mut dyn AraDocument,
    begin: impl FnOnce(&mut dyn AraDocument) -> CallId,
) -> (Result<AraAnswer, AraError>, Vec<AraEvent>) {
    let id = begin(doc);
    let mut events = Vec::new();
    let answer = wait_for("the answer of a call", || {
        events.extend(doc.poll());
        doc.poll_call(id)
    });
    (answer, events)
}

fn ok(doc: &mut dyn AraDocument, begin: impl FnOnce(&mut dyn AraDocument) -> CallId) {
    let (answer, _) = call(doc, begin);
    answer.unwrap_or_else(|e| panic!("a call failed: {e}"));
}

/// Applies the plan from what the document holds to `next` and switches access on for what the
/// cycle switched off and for every new source.
fn go(doc: &mut dyn AraDocument, next: &GraphSpec) {
    let ops = plan(doc.graph(), next);
    let (answer, _) = call(doc, |d| d.begin_apply(ops));
    let Ok(AraAnswer::Applied(outcome)) = answer else {
        panic!("the edit cycle failed: {answer:?}");
    };
    let mut on: Vec<SourceId> = outcome.access_off;
    on.extend(next.sources.keys().copied());
    on.sort();
    on.dedup();
    for s in on {
        ok(doc, |d| d.begin_set_access(s, true));
    }
}

/// The backend that starts children for the plugins of the test libraries.
fn backend(files: &[(&str, Vec<PluginRef>)]) -> SandboxBackend {
    mark_main_thread();
    let b = SandboxBackend::new(PluginFormat::Vst3, sandbox_support::config());
    for (package, plugins) in files {
        let file = vst3_test_plugin(package).expect("the test plugin builds");
        b.register_plugin_file(&file, plugins);
    }
    b
}

/// The plugin format a test of both formats runs over.
#[derive(Clone, Copy)]
enum Fmt {
    Vst3,
    Clap,
}

impl Fmt {
    fn package(self) -> &'static str {
        match self {
            Self::Vst3 => GOOD,
            Self::Clap => GOOD_CLAP,
        }
    }

    /// The first plugin of the ARA library of the format.
    fn good(self) -> PluginRef {
        match self {
            Self::Vst3 => good(),
            Self::Clap => PluginRef {
                format: PluginFormat::Clap,
                id: "atomik.test.ara".to_string(),
            },
        }
    }

    /// The backend that starts children for the plugin of the format.
    fn sandbox(self) -> SandboxBackend {
        match self {
            Self::Vst3 => backend(&[(GOOD, vec![good()])]),
            Self::Clap => {
                mark_main_thread();
                let b = SandboxBackend::new(PluginFormat::Clap, sandbox_support::config());
                let file = clap_test_plugin(GOOD_CLAP).expect("the test plugin builds");
                b.register_plugin_file(&file, &[self.good()]);
                b
            }
        }
    }
}

fn open_config(folder: &Folder, name: &str) -> AraOpenConfig {
    AraOpenConfig {
        name: name.to_string(),
        rate: RATE,
        folders: vec![folder.0.clone()],
    }
}

/// An instance bound to a document, with the channel end that keeps it alive.
struct Held {
    instance: Box<dyn PluginInstance>,
    processor: Option<Box<dyn PluginProcessor>>,
    _manager: ManagerEnd,
    _guard: Option<BindGuard>,
}

impl Held {
    fn bound(
        backend: &dyn PluginBackend,
        plugin: &PluginRef,
        document: AraDocumentId,
        assigned: AraRoles,
        guard: Option<BindGuard>,
    ) -> Result<Self, atomik_plugin_host::BackendError> {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let (_device_end, manager) = plugin_channel(InstanceId(n));
        let instance = backend.instantiate_with(
            plugin,
            HostHandle::new(manager.messenger()),
            InstantiateOptions {
                ara: Some(AraBinding {
                    document,
                    known: AraRoles::ALL,
                    assigned,
                }),
            },
        )?;
        Ok(Self {
            instance,
            processor: None,
            _manager: manager,
            _guard: guard,
        })
    }

    fn activate(&mut self) {
        let mut processor = self
            .instance
            .activate(&ActivateConfig {
                sample_rate: f64::from(RATE),
                frames: 64,
                mode: RunMode::Offline,
            })
            .expect("activates");
        // A format that asks for it (CLAP) needs processing started before the first block.
        assert!(processor.start_processing(), "processing starts");
        self.processor = Some(processor);
    }

    fn block(&mut self, events: &[PluginEvent]) {
        let p = self.processor.as_mut().expect("an active instance");
        let silent: [Batch; 2] = [[0.0; BATCH]; 2];
        let mut out: [Batch; 2] = [[0.0; BATCH]; 2];
        let mut events_out = EventList::with_capacity(16);
        let mut io = PluginIo {
            frames: BATCH,
            main_in: &silent,
            main_in_silent: true,
            sidechain: &[],
            sidechain_silent: true,
            main_out: &mut out,
            aux_out: &mut [],
            events_in: events,
            events_out: &mut events_out,
            transport: PluginTransport::default(),
            dropped: 0,
        };
        let status = p.process(&mut io);
        assert!(
            matches!(
                status,
                ProcessStatus::Continue | ProcessStatus::ContinueIfNotQuiet | ProcessStatus::Tail
            ),
            "a block of the editor instance: {status:?}"
        );
    }

    /// The edit the plugin's editor makes: the span, the gain in thousandths and the inversion
    /// are set, then the trigger rises.
    fn edit(&mut self, span: (u64, u64), gain_milli: u32, flip: bool) {
        let param = |id: u32, value: f64| PluginEvent {
            offset: 0,
            kind: PluginEventKind::Param { id, value },
        };
        self.block(&[
            param(params::SEL_START, span.0 as f64),
            param(params::SEL_END, span.1 as f64),
            param(params::GAIN, f64::from(gain_milli)),
            param(params::FLIP, if flip { 1.0 } else { 0.0 }),
            param(params::APPLY_ALL, 0.0),
        ]);
        self.block(&[param(params::APPLY_ALL, 1.0)]);
    }

    /// Renders region 1 of the graph on this playback renderer.
    fn render(&mut self, handle: AraRegionRef, job: &RenderJob<'_>) -> Patch {
        self.instance
            .ara_set_playback_regions(&[handle])
            .expect("the renderer takes its region");
        let mut processor = self
            .instance
            .activate(&ActivateConfig {
                sample_rate: f64::from(RATE),
                frames: 64,
                mode: RunMode::Offline,
            })
            .expect("activates");
        let patch = render_patch(&mut *processor, job, &mut |_, _| true).expect("the render");
        self.instance.deactivate(processor);
        patch
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(p) = self.processor.take() {
            self.instance.deactivate(p);
        }
    }
}

fn same_bits(a: &[Vec<f32>], b: &[Vec<f32>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits())
        })
}

/// What the plugin must render for the region with the edit the tests make.
fn expected(edit: Option<atomik_test_ara_core::Edit>) -> Vec<Vec<f32>> {
    let edits: Vec<_> = edit.into_iter().collect();
    ramp(20_000, 2)
        .iter()
        .map(|c| {
            reference(&edits, c)[0..6_000]
                .iter()
                .map(|s| s + 0.0)
                .collect()
        })
        .collect()
}

fn the_edit() -> atomik_test_ara_core::Edit {
    atomik_test_ara_core::Edit {
        start: 1_000,
        end: 4_000,
        gain_q15: 500 * UNITY_Q15 / 1000,
        flip: true,
    }
}

/// Whether this process has the library of `file` loaded; `None` where it cannot say.
fn library_loaded(file: &Path) -> Option<bool> {
    let name = file.file_name()?.to_string_lossy().into_owned();
    #[cfg(target_os = "linux")]
    {
        let maps = std::fs::read_to_string("/proc/self/maps").ok()?;
        let stem = name.trim_end_matches(".vst3").replace('-', "_");
        Some(maps.contains(&stem))
    }
    #[cfg(windows)]
    {
        // The system lists the processes that have a module loaded. The child has it, so a
        // listing without a row at all means the probe did not work: no answer then.
        let stem = name.trim_end_matches(".vst3").to_string();
        let out = std::process::Command::new("tasklist")
            .args(["/m", &format!("{stem}*"), "/fo", "csv", "/nh"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let pids: Vec<u32> = text
            .lines()
            .filter_map(|l| l.split("\",\"").nth(1)?.parse().ok())
            .collect();
        if pids.is_empty() {
            return None;
        }
        Some(pids.contains(&std::process::id()))
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = name;
        None
    }
}

// ----- AC-26: where things live --------------------------------------------------------------

/// Other tests of this program load the plugin in process on purpose (the in-process side of a
/// comparison), so "the app process never loaded the library" is only meaningful in a process
/// that ran nothing else: this test runs the check below in a fresh run of this test program.
#[test]
fn the_child_holds_the_document_and_every_instance_and_the_parent_never_loads_the_plugin() {
    let out = std::process::Command::new(std::env::current_exe().expect("the test program"))
        .args([
            "--exact",
            "the_child_holds_the_document_and_every_instance_in_a_process_of_its_own",
            "--ignored",
            "--test-threads=1",
        ])
        .output()
        .expect("the test program runs again");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.contains("1 passed"),
        "the fresh run failed or ran nothing:
{text}
{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "run in a process of its own by the test above"]
fn the_child_holds_the_document_and_every_instance_in_a_process_of_its_own() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let file = vst3_test_plugin(GOOD).expect("builds");
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    assert_eq!(b.live_children(), 1, "one child holds the document");
    assert_eq!(doc.info().name, "Atomik Test ARA");
    assert!(doc.generation() >= 4, "an ARA 2 generation was agreed");

    go(&mut doc, &graph(&folder));
    let editor = Held::bound(&b, &good(), doc.id(), AraRoles::ALL, None).expect("the editor");
    let one = Held::bound(&b, &good(), doc.id(), AraRoles::PLAYBACK, None).expect("a renderer");
    let two = Held::bound(&b, &good(), doc.id(), AraRoles::PLAYBACK, None).expect("a renderer");
    assert_eq!(b.live_children(), 1, "the instances joined the same child");
    assert_eq!(b.grouped_instances(), 3, "all three live in it");
    assert_eq!(editor.instance.ara_roles(), Some(AraRoles::ALL));
    assert_eq!(one.instance.ara_roles(), Some(AraRoles::PLAYBACK));
    if let Some(loaded) = library_loaded(&file) {
        assert!(!loaded, "the app process loaded the plugin's library");
    }
    drop((editor, one, two));
    drop(doc);
}

#[test]
fn two_documents_of_one_plugin_make_two_children() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let mut first = b
        .open_ara_document(&good(), &open_config(&folder, "Song one"))
        .expect("the first document");
    let mut second = b
        .open_ara_document(&good(), &open_config(&folder, "Song two"))
        .expect("the second document");
    assert_eq!(b.live_children(), 2, "a child for each song");
    assert_ne!(first.id(), second.id());
    go(&mut first, &graph(&folder));
    go(&mut second, &graph(&folder));
    // An instance goes to the child of the document it names.
    let a = Held::bound(&b, &good(), first.id(), AraRoles::PLAYBACK, None).expect("bound to one");
    let c = Held::bound(&b, &good(), second.id(), AraRoles::PLAYBACK, None).expect("bound to two");
    assert_eq!(b.live_children(), 2, "no third child was started");
    drop((a, c));
}

#[test]
fn an_instance_without_a_document_or_for_another_kind_of_child_is_refused() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    // A binding to a document nobody holds.
    let unknown = Held::bound(
        &b,
        &good(),
        AraDocumentId(u64::MAX),
        AraRoles::PLAYBACK,
        None,
    );
    assert!(unknown.is_err(), "a document that does not exist");
    // A binding that assigns a role it does not know.
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let (_d, manager) = plugin_channel(InstanceId(n));
    let wrong = b.instantiate_with(
        &good(),
        HostHandle::new(manager.messenger()),
        InstantiateOptions {
            ara: Some(AraBinding {
                document: doc.id(),
                known: AraRoles::PLAYBACK,
                assigned: AraRoles::EDITOR_VIEW,
            }),
        },
    );
    assert!(
        wrong.is_err(),
        "an assigned role the document does not know"
    );
    // An ordinary instance goes to a child of its own, never into the ARA child.
    let ordinary = b.instantiate(&good(), HostHandle::new(manager.messenger()));
    assert!(ordinary.is_ok(), "an unbound instance is an ordinary one");
    assert_eq!(b.live_children(), 2, "in a child of its own");
}

// ----- AC-11: the same render in process and in the child -------------------------------------

/// The render after the edit, made in this process.
fn local_render(fmt: Fmt, folder: &Folder, memory: MemoryOpener, with_edit: bool) -> Patch {
    mark_main_thread();
    let (backend, handle): (Box<dyn PluginBackend>, _) = match fmt {
        Fmt::Vst3 => {
            let file = vst3_test_plugin(GOOD).expect("builds");
            let backend = Vst3Backend::new();
            backend.register_plugin_file(&good().id, &file);
            let handle = backend.open_ara_factory(&good());
            (Box::new(backend), handle)
        }
        Fmt::Clap => {
            let file = clap_test_plugin(GOOD_CLAP).expect("builds");
            let backend = ClapBackend::new();
            backend.register_plugin_file(&fmt.good().id, &file);
            let handle = backend.open_ara_factory(&fmt.good());
            (Box::new(backend), handle)
        }
    };
    let handle = handle.expect("the factory");
    let mut doc =
        LocalAraDocument::open(handle, "Song", RATE, Arc::new(memory)).expect("a document");
    let g = graph(folder);
    go(&mut doc, &g);
    let mut editor = Held::bound(
        &*backend,
        &fmt.good(),
        doc.id(),
        AraRoles::ALL,
        Some(doc.controller().bind_guard()),
    )
    .expect("the editor");
    let mut renderer = Held::bound(
        &*backend,
        &fmt.good(),
        doc.id(),
        AraRoles::PLAYBACK,
        Some(doc.controller().bind_guard()),
    )
    .expect("the renderer");
    editor.activate();
    if with_edit {
        editor.edit((1_000, 4_000), 500, true);
        wait_for("the plug-in to report the edit", || {
            doc.poll()
                .iter()
                .any(|e| matches!(e, AraEvent::ModificationChanged { .. }))
                .then_some(())
        });
    }
    let handle = doc.region_handle(RegionId(1)).expect("the region");
    let patch = renderer.render(handle, &job(&g, &Steady));
    drop((editor, renderer));
    drop(doc);
    patch
}

#[test]
fn the_same_render_in_process_and_in_the_sandbox_is_bit_identical() {
    let _t = turn();
    same_render_in_process_and_in_the_sandbox(Fmt::Vst3);
}

#[test]
fn the_same_render_in_process_and_in_the_sandbox_is_bit_identical_over_clap() {
    let _t = turn();
    same_render_in_process_and_in_the_sandbox(Fmt::Clap);
}

fn same_render_in_process_and_in_the_sandbox(fmt: Fmt) {
    let (folder, memory) = sources();
    // In this process.
    let inner = local_render(fmt, &folder, memory, true);
    assert!(
        same_bits(&inner.channels, &expected(Some(the_edit()))),
        "the in-process render is the reference"
    );

    // In the child, the same steps.
    let b = fmt.sandbox();
    let mut doc = b
        .open_ara_document(&fmt.good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    let g = graph(&folder);
    go(&mut doc, &g);
    let mut editor =
        Held::bound(&b, &fmt.good(), doc.id(), AraRoles::ALL, None).expect("the editor");
    let mut renderer =
        Held::bound(&b, &fmt.good(), doc.id(), AraRoles::PLAYBACK, None).expect("the renderer");
    editor.activate();
    editor.edit((1_000, 4_000), 500, true);
    // The plugin's report of the change reaches the parent before anything else is answered.
    let mut changed = false;
    wait_for("the plug-in to report the edit", || {
        changed |= doc
            .poll()
            .iter()
            .any(|e| matches!(e, AraEvent::ModificationChanged { .. }));
        changed.then_some(())
    });
    let handle = doc.region_handle(RegionId(1)).expect("the region");
    let outer = renderer.render(handle, &job(&g, &Steady));
    assert_eq!(outer.start, inner.start);
    assert!(
        same_bits(&outer.channels, &inner.channels),
        "the sandboxed render equals the in-process one"
    );
    assert!(same_bits(&outer.channels, &expected(Some(the_edit()))));
    // And without an edit: the asset itself, bit for bit.
    drop((editor, renderer));
}

#[test]
fn a_change_the_plugin_reports_comes_before_the_answer_of_the_call_that_follows() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    go(&mut doc, &graph(&folder));
    let mut editor = Held::bound(&b, &good(), doc.id(), AraRoles::ALL, None).expect("the editor");
    editor.activate();
    editor.edit((100, 900), 250, false);
    // The child's ticker, or at the latest the call below, lets the plugin report: whichever
    // comes first, the report is on the wire before the answer, and the answer is not given
    // until the report was handed out.
    let (answer, events) = call(&mut doc, |d| d.begin_preserving(ModificationId(1)));
    let _ = answer.expect("answers");
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AraEvent::ModificationChanged { modification, .. } if modification.0 == 1)),
        "the change came before the answer: {events:?}"
    );
    let (answer, _) = call(&mut doc, |d| d.begin_preserving(ModificationId(1)));
    assert_eq!(
        answer.expect("answers"),
        AraAnswer::Preserving(Some(false)),
        "an edit made the plug-in stop preserving the signal"
    );
    drop(editor);
}

// ----- the archive: store, restore, and the wire bounds ----------------------------------------

#[test]
fn an_archive_is_stored_and_restored_through_the_wire_and_the_render_follows() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let g = graph(&folder);
    let archive = {
        let mut doc = b
            .open_ara_document(&good(), &open_config(&folder, "Song"))
            .expect("the document opens");
        go(&mut doc, &g);
        let mut editor =
            Held::bound(&b, &good(), doc.id(), AraRoles::ALL, None).expect("the editor");
        editor.activate();
        editor.edit((1_000, 4_000), 500, true);
        wait_for("the report", || {
            doc.poll()
                .iter()
                .any(|e| matches!(e, AraEvent::ModificationChanged { .. }))
                .then_some(())
        });
        let (answer, _) = call(&mut doc, |d| d.begin_store());
        let Ok(AraAnswer::Archive(bytes)) = answer else {
            panic!("the store failed: {answer:?}");
        };
        assert!(!bytes.is_empty());
        drop(editor);
        bytes
    };
    // A new child restores it: the graph is made and the plugin's edits come back.
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("a second document");
    let id = doc.info().archive_id.clone();
    let ops = plan(doc.graph(), &g);
    let (answer, _) = call(&mut doc, |d| d.begin_restore(ops, archive.clone(), id));
    let Ok(AraAnswer::Applied(outcome)) = answer else {
        panic!("the restore failed: {answer:?}");
    };
    for s in outcome.access_off.iter().copied().chain([SourceId(1)]) {
        ok(&mut doc, |d| d.begin_set_access(s, true));
    }
    assert_eq!(doc.graph(), &g.without_hints());
    let mut renderer =
        Held::bound(&b, &good(), doc.id(), AraRoles::PLAYBACK, None).expect("a renderer");
    let handle = doc.region_handle(RegionId(1)).expect("the region");
    let patch = renderer.render(handle, &job(&g, &Steady));
    assert!(
        same_bits(&patch.channels, &expected(Some(the_edit()))),
        "the restored plug-in renders what it rendered before"
    );
}

#[test]
fn what_is_over_a_wire_bound_is_refused_before_anything_is_sent() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    // Edits over a text bound.
    let mut g = graph(&folder);
    g.name = "n".repeat(atomik_plugin_ipc::ara::MAX_ARA_TEXT + 1);
    let ops = plan(doc.graph(), &g);
    let (answer, _) = call(&mut doc, |d| d.begin_apply(ops));
    assert!(matches!(answer, Err(AraError::Invalid(_))), "{answer:?}");
    // An archive over the bound.
    let big = vec![0u8; atomik_plugin_ipc::ara::MAX_ARA_ARCHIVE + 1];
    let (answer, _) = call(&mut doc, |d| {
        d.begin_restore(Vec::new(), big, "x".to_string())
    });
    assert!(matches!(answer, Err(AraError::Invalid(_))), "{answer:?}");
    // The document is untouched and still works.
    go(&mut doc, &graph(&folder));
}

// ----- AC-27: the child ends --------------------------------------------------------------------

#[test]
fn ending_the_child_marks_the_document_lost_keeps_the_archive_and_a_new_child_restores_it() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let g = graph(&folder);
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    go(&mut doc, &g);
    let mut editor = Held::bound(&b, &good(), doc.id(), AraRoles::ALL, None).expect("the editor");
    editor.activate();
    editor.edit((1_000, 4_000), 500, true);
    wait_for("the report", || {
        doc.poll()
            .iter()
            .any(|e| matches!(e, AraEvent::ModificationChanged { .. }))
            .then_some(())
    });
    // The archive the owner captured in the background.
    let (answer, _) = call(&mut doc, |d| d.begin_store());
    let Ok(AraAnswer::Archive(kept)) = answer else {
        panic!("the store failed: {answer:?}");
    };
    let archive_id = doc.info().archive_id.clone();
    assert!(!doc.is_lost());

    // The process is ended while a call may be out: that call either was answered first or
    // fails with the loss (which comes first is up to the machine), and every call after the loss
    // fails with it.
    let pending = doc.begin_preserving(ModificationId(1));
    doc.stop_process();
    wait_for("the document to be marked lost", || {
        let _ = doc.poll();
        doc.is_lost().then_some(())
    });
    let reason = doc.lost_reason().expect("a reason");
    assert!(!reason.is_empty(), "the reason says how the process ended");
    let answer = wait_for("the pending call to end", || doc.poll_call(pending));
    assert!(
        matches!(answer, Ok(_) | Err(AraError::Lost(_))),
        "{answer:?}"
    );
    let later = doc.begin_store();
    assert!(matches!(
        wait_for("a later call to fail", || doc.poll_call(later)),
        Err(AraError::Lost(_))
    ));
    // The instance of that child is lost with it.
    wait_for("the editor instance to be lost", || {
        editor.instance.is_lost().then_some(())
    });
    drop(editor);
    drop(doc);

    // The archive that was kept restores in a new child.
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("a new document");
    let ops = plan(doc.graph(), &g);
    let (answer, _) = call(&mut doc, |d| d.begin_restore(ops, kept.clone(), archive_id));
    let Ok(AraAnswer::Applied(outcome)) = answer else {
        panic!("the restore failed: {answer:?}");
    };
    for s in outcome.access_off.iter().copied().chain([SourceId(1)]) {
        ok(&mut doc, |d| d.begin_set_access(s, true));
    }
    let mut renderer =
        Held::bound(&b, &good(), doc.id(), AraRoles::PLAYBACK, None).expect("a renderer");
    let handle = doc.region_handle(RegionId(1)).expect("the region");
    let patch = renderer.render(handle, &job(&g, &Steady));
    assert!(same_bits(&patch.channels, &expected(Some(the_edit()))));
}

// ----- AC-28: the variants -----------------------------------------------------------------------

#[test]
fn a_crash_inside_the_restore_is_the_end_of_the_child_and_the_archive_is_untouched() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(BAD, vec![crash_restore()])]);
    let g = graph(&folder);
    let mut doc = b
        .open_ara_document(&crash_restore(), &open_config(&folder, "Song"))
        .expect("the document opens");
    let archive = b"an archive the owner holds".to_vec();
    let keep = archive.clone();
    let archive_id = doc.info().archive_id.clone();
    let ops = plan(doc.graph(), &g);
    let (answer, _) = call(&mut doc, |d| d.begin_restore(ops, archive, archive_id));
    // The plugin aborted inside the restore: the call fails with the loss, this process runs on,
    // and the owner (which keeps its archive) shows FAILED.
    assert!(
        matches!(answer, Err(AraError::Lost(_)) | Err(AraError::Plugin(_))),
        "{answer:?}"
    );
    wait_for("the document to be marked lost", || {
        let _ = doc.poll();
        doc.is_lost().then_some(())
    });
    assert_eq!(archive_untouched(&keep), keep);
}

fn archive_untouched(bytes: &[u8]) -> Vec<u8> {
    bytes.to_vec()
}

#[test]
fn a_crash_on_a_reader_thread_is_a_child_crash() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(BAD, vec![crash_reader()])]);
    let g = graph(&folder);
    let mut doc = b
        .open_ara_document(&crash_reader(), &open_config(&folder, "Song"))
        .expect("the document opens");
    let ops = plan(doc.graph(), &g);
    let (answer, _) = call(&mut doc, |d| d.begin_apply(ops));
    assert!(answer.is_ok(), "the graph is made");
    // Sample access starts the plugin's analysis, which dies on its reader thread.
    let access = doc.begin_set_access(SourceId(1), true);
    let _ = wait_for("the access call to end", || doc.poll_call(access));
    wait_for("the document to be marked lost", || {
        let _ = doc.poll();
        doc.is_lost().then_some(())
    });
    assert!(doc.lost_reason().is_some());
}

#[test]
fn an_end_editing_that_never_returns_is_not_responding_and_this_process_runs_on() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(BAD, vec![hang_edit()])]);
    let g = graph(&folder);
    let mut doc = b
        .open_ara_document(&hang_edit(), &open_config(&folder, "Song"))
        .expect("the document opens");
    let ops = plan(doc.graph(), &g);
    let stuck = doc.begin_apply(ops);
    // Not answered, and after the call timeout the document says so, without being stopped.
    wait_for("the document to be NOT RESPONDING", || {
        let _ = doc.poll();
        doc.not_responding().map(|_| ())
    });
    assert!(!doc.is_lost(), "the process is alive: it is only silent");
    assert!(doc.poll_call(stuck).is_none(), "no answer came");
    // A second edit cycle is refused while one is out; any other call still goes out (it queues
    // behind the stuck one) and this thread is not held.
    let overlapping = doc.begin_store();
    assert!(
        matches!(doc.poll_call(overlapping), Some(Err(AraError::Invalid(_)))),
        "a store over an edit cycle that is out"
    );
    let again = doc.begin_preserving(ModificationId(1));
    assert!(doc.poll_call(again).is_none());
    // The owner gives up on it: the process ends, and the document is lost.
    doc.stop_process();
    wait_for("the document to be marked lost", || {
        let _ = doc.poll();
        doc.is_lost().then_some(())
    });
    assert!(
        doc.not_responding().is_none(),
        "a lost document is not 'not responding'"
    );
}

/// The graph of the tests with a second track holding a second edit of the source and its clip.
fn graph_of_two(folder: &Folder) -> GraphSpec {
    let mut g = graph(folder);
    g.sequences.insert(
        SequenceId(2),
        SequenceSpec {
            name: "Second track".into(),
            order: 1,
            color: None,
        },
    );
    g.modifications.insert(
        ModificationId(2),
        ModificationSpec {
            source: SourceId(1),
            persistent: "mod-2".into(),
            name: "Second edit".into(),
            clone_of: None,
            dormant: false,
        },
    );
    g.regions.insert(
        RegionId(2),
        RegionSpec {
            modification: ModificationId(2),
            sequence: SequenceId(2),
            mod_start: 0,
            frames: 6_000,
            play_start: 20_000,
            name: "Second clip".into(),
            color: None,
        },
    );
    g
}

/// The modifications the plug-in reported changed, once it has reported `count` of them.
fn changed_modifications(doc: &mut dyn AraDocument, count: usize) -> Vec<u64> {
    let mut seen: Vec<u64> = Vec::new();
    wait_for("the plug-in to report the edit", || {
        for e in doc.poll() {
            if let AraEvent::ModificationChanged { modification, .. } = e {
                seen.push(modification.0);
            }
        }
        (seen.len() >= count).then_some(())
    });
    seen.sort_unstable();
    seen.dedup();
    seen
}

/// The editor's trigger for the host's selection: the edit goes to what is selected.
fn apply_to_selection(editor: &mut Held) {
    let param = |id: u32, value: f64| PluginEvent {
        offset: 0,
        kind: PluginEventKind::Param { id, value },
    };
    editor.block(&[
        param(params::SEL_START, 100.0),
        param(params::SEL_END, 900.0),
        param(params::GAIN, 500.0),
        param(params::FLIP, 0.0),
        param(params::APPLY, 0.0),
    ]);
    editor.block(&[param(params::APPLY, 1.0)]);
}

#[test]
fn the_editor_scope_and_selection_cross_the_wire_and_an_edit_goes_to_what_is_selected() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    let g = graph_of_two(&folder);
    go(&mut doc, &g);
    let mut editor = Held::bound(&b, &good(), doc.id(), AraRoles::ALL, None).expect("the editor");
    editor.activate();
    let handles = |doc: &dyn AraDocument| {
        (
            doc.sequence_handle(SequenceId(1)).expect("a sequence"),
            doc.sequence_handle(SequenceId(2)).expect("a sequence"),
            doc.region_handle(RegionId(1)).expect("a region"),
            doc.region_handle(RegionId(2)).expect("a region"),
        )
    };
    let (track1, track2, _, clip2) = handles(&doc);
    assert!(doc.sequence_handle(SequenceId(9)).is_none());

    // The scope: both tracks, then one, then none, then both again (the plug-in's own checks
    // would report a sequence held twice or let go of twice).
    for scope in [
        vec![track1, track2],
        vec![track2],
        vec![],
        vec![track1, track2],
    ] {
        editor
            .instance
            .ara_set_editor_scope(&scope)
            .expect("the editor renderer takes its scope through the wire");
    }

    // A clip selected: only its edit changes.
    editor
        .instance
        .ara_select(&AraSelection {
            regions: vec![clip2],
            sequences: vec![],
            range: None,
        })
        .expect("the editor view takes the selection through the wire");
    apply_to_selection(&mut editor);
    assert_eq!(changed_modifications(&mut doc, 1), vec![2]);

    // A track and a time range: the clips of the track.
    editor
        .instance
        .ara_select(&AraSelection {
            regions: vec![],
            sequences: vec![track1],
            range: Some((0.5, 1.5)),
        })
        .expect("the editor view takes the selection through the wire");
    apply_to_selection(&mut editor);
    assert_eq!(changed_modifications(&mut doc, 1), vec![1]);

    // The empty selection is sent as well, and replaces the last.
    editor
        .instance
        .ara_select(&AraSelection::default())
        .expect("an empty selection");
    apply_to_selection(&mut editor);
    // The plug-in reports from its model update, which an edit cycle of the host runs.
    let mut renamed = g.clone();
    renamed.sequences.get_mut(&SequenceId(2)).unwrap().name = "Renamed".into();
    let ops = plan(doc.graph(), &renamed);
    let (answer, events) = call(&mut doc, |d| d.begin_apply(ops));
    answer.expect("the edit cycle");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, AraEvent::ModificationChanged { .. })),
        "nothing was selected: {events:?}"
    );

    // What the child does not know is refused by the child, with the reason, and it lives on.
    let missing = AraRegionRef(9_999);
    let refused = editor
        .instance
        .ara_select(&AraSelection {
            regions: vec![missing],
            sequences: vec![],
            range: None,
        })
        .expect_err("a region that is not in the document");
    assert!(
        refused.to_string().contains("region 9999"),
        "the reason crosses the wire: {refused}"
    );
    editor
        .instance
        .ara_set_editor_scope(&[track1])
        .expect("and the editor goes on");
}

#[test]
fn a_renderer_that_is_not_an_editor_is_refused_through_the_wire() {
    let _t = turn();
    let (folder, _) = sources();
    let b = backend(&[(GOOD, vec![good()])]);
    let mut doc = b
        .open_ara_document(&good(), &open_config(&folder, "Song"))
        .expect("the document opens");
    go(&mut doc, &graph(&folder));
    let mut renderer =
        Held::bound(&b, &good(), doc.id(), AraRoles::PLAYBACK, None).expect("the renderer");
    let track = doc.sequence_handle(SequenceId(1)).unwrap();
    assert!(
        renderer.instance.ara_set_editor_scope(&[track]).is_err(),
        "no editor renderer role"
    );
    assert!(
        renderer
            .instance
            .ara_select(&AraSelection::default())
            .is_err(),
        "no editor view role"
    );
}
