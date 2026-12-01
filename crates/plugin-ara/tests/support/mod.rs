//! Shared helpers of the end-to-end tests: the strict ARA test plugin loaded as a VST3 or a CLAP
//! library in the test process, a document over it, the graph the tests build and the polling that
//! waits for the plug-in's own threads.
#![allow(dead_code)] // Justification: each test binary uses a different subset of the helpers.

#[path = "../../../plugin-vst3/tests/support/ara_host.rs"]
pub mod ara_host;

use ara_host::Module;
use atomik_ara_api::{ARAFactory, vst3 as ids};
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_plugin_ara::*;
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::testing::{clap_test_plugin, vst3_test_plugin};
use atomik_plugin_host::{
    AraBinding, AraFactoryHandle, AraRoles, HostHandle, InstanceId, InstantiateOptions, ManagerEnd,
    PluginBackend, PluginInstance, mark_main_thread, plugin_channel,
};
use atomik_plugin_vst3::Vst3Backend;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const ARA: &str = "atomik-test-vst3-ara";
pub const ARA_BAD: &str = "atomik-test-vst3-ara-bad";
pub const ARA_CLAP: &str = "atomik-test-clap-ara";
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

/// The strict plug-in's records of what it found wrong in the host's calls, read through the test
/// hooks of its library: the VST3 module, or the CLAP file loaded a second time (the operating
/// system gives the same instance, so the records are shared).
pub enum Records {
    Vst3(Module),
    Clap(libloading::Library),
}

impl Records {
    fn hook(lib: &libloading::Library, name: &[u8]) -> u64 {
        // SAFETY: the symbol is the library's test hook with this signature.
        unsafe {
            let f: libloading::Symbol<ara_host::HookFn> = lib.get(name).expect("hook");
            f()
        }
    }

    /// How many misuses of the ARA interface the plug-in has recorded.
    pub fn violations(&self) -> u64 {
        match self {
            Self::Vst3(m) => m.violations(),
            Self::Clap(l) => Self::hook(l, b"atomik_ara_violation_count\0"),
        }
    }

    /// Calls of `initializeARA` not yet matched by `uninitializeARA`.
    pub fn init_count(&self) -> u64 {
        match self {
            Self::Vst3(m) => m.init_count(),
            Self::Clap(l) => Self::hook(l, b"atomik_ara_init_count\0"),
        }
    }
}

/// A library scanned by a backend of its own and loaded a second time, to read its strict
/// plug-in's records.
pub struct Rig {
    pub backend: Box<dyn PluginBackend>,
    pub module: Records,
    /// The first plugin of the library (the normal one).
    pub plugin: PluginRef,
    /// The scanned plugins by name (CLAP: a factory is asked of the backend by plugin).
    named: Vec<(String, PluginRef)>,
    /// The factories the backend opened: they keep the library loaded and initialised.
    factories: RefCell<Vec<AraFactoryHandle>>,
}

impl Rig {
    pub fn open(package: &str) -> Self {
        mark_main_thread();
        let path = vst3_test_plugin(package).expect("the test plugin builds");
        let backend = Vst3Backend::new();
        backend.scan_file(&path).expect("the library scans");
        let module = Module::open_path(&path);
        assert_eq!(module.violations(), 0, "a clean start");
        Self {
            backend: Box::new(backend),
            module: Records::Vst3(module),
            plugin: ara_plugin(),
            named: Vec::new(),
            factories: RefCell::new(Vec::new()),
        }
    }

    /// As [`Rig::open`], for the CLAP library of `package`.
    pub fn open_clap(package: &str) -> Self {
        mark_main_thread();
        let path: PathBuf = clap_test_plugin(package).expect("the test plugin builds");
        let backend = ClapBackend::new();
        let found = backend.scan_file(&path).expect("the library scans");
        let named = found
            .iter()
            .map(|p| (p.layout.name.clone(), p.plugin.clone()))
            .collect();
        let module = Records::Clap(load(&path));
        assert_eq!(module.violations(), 0, "a clean start");
        Self {
            backend: Box::new(backend),
            module,
            plugin: PluginRef {
                format: PluginFormat::Clap,
                id: "atomik.test.ara".to_string(),
            },
            named,
            factories: RefCell::new(Vec::new()),
        }
    }

    /// The `ARAFactory` of the plugin named `name` (VST3: the ARA class of that name).
    pub fn factory(&self, name: &str) -> *const ARAFactory {
        match &self.module {
            Records::Vst3(module) => {
                let index = module
                    .classes()
                    .iter()
                    .position(|c| c.1 == ids::MAIN_FACTORY_CLASS && c.2 == name)
                    .expect("an ARA class of that name");
                module.ara_factory(index)
            }
            Records::Clap(_) => {
                let plugin = &self
                    .named
                    .iter()
                    .find(|(n, _)| n == name)
                    .expect("a plugin of that name")
                    .1;
                let handle = self
                    .backend
                    .open_ara_factory(plugin)
                    .expect("the plugin's ARA factory");
                let address = handle.factory() as *const ARAFactory;
                self.factories.borrow_mut().push(handle);
                address
            }
        }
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

/// Loads the CLAP file a backend loaded: the operating system gives one instance of the library.
fn load(path: &Path) -> libloading::Library {
    // SAFETY: loading the test library runs its entry code; it is a test plugin of this
    // repository.
    unsafe { libloading::Library::new(path) }.expect("loads")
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
        .instantiate_with(&rig.plugin, HostHandle::new(manager.messenger()), options)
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

// ----- the song's tempo, the renderer and the editor -------------------------------------------

use atomik_core::{BATCH, Batch, PPQ, TempoPoint as CoreTempoPoint, TempoTable};
use atomik_device_sdk::RunMode;
use atomik_plugin_host::{
    ActivateConfig, EventList, PluginEvent, PluginEventKind, PluginIo, PluginProcessor,
    PluginTransport, ProcessStatus,
};
use atomik_test_ara_core::instance::params;

/// The song's tempo map, the one the engine uses, behind the host core's view of it.
pub struct Song {
    pub table: TempoTable,
    pub bars: Vec<BarPoint>,
}

impl Song {
    /// Events are `(quarter, bpm, ramps to the next)`.
    pub fn new(events: &[(i64, f64, bool)], bars: Vec<BarPoint>) -> Self {
        let points: Vec<CoreTempoPoint> = events
            .iter()
            .map(|&(quarters, bpm, ramp)| CoreTempoPoint {
                tick: quarters * PPQ,
                bpm,
                ramp,
            })
            .collect();
        Self {
            table: TempoTable::new(&points).expect("a valid tempo map"),
            bars,
        }
    }

    /// Steps at quarter 16 and 32, a ramp from 100 to 200 BPM over quarters 32 to 48, then 200;
    /// eight bars of 4/4, four of 3/4, then 7/8.
    pub fn stepped_and_ramped() -> Self {
        Self::new(
            &[
                (0, 120.0, false),
                (16, 90.0, false),
                (32, 100.0, true),
                (48, 200.0, false),
            ],
            vec![bar(0.0, 4, 4), bar(32.0, 3, 4), bar(44.0, 7, 8)],
        )
    }

    pub fn rate() -> f64 {
        f64::from(RATE)
    }

    /// The song frame of a quarter note position, as the song rounds it.
    pub fn frame_of_quarter(&self, quarter: f64) -> u64 {
        self.table
            .map()
            .song_frame((quarter * PPQ as f64).round() as i64, Self::rate())
    }

    pub fn context(&self, end_frame: u64) -> ContextSpec {
        musical_context("Song", self, end_frame)
    }
}

impl TempoLookup for Song {
    fn quarter_at(&self, frame: f64) -> f64 {
        self.table.map().tick(frame, Self::rate()) / PPQ as f64
    }
    fn frame_at(&self, quarter: f64) -> f64 {
        self.table.map().frame(quarter * PPQ as f64, Self::rate())
    }
    fn bpm_at(&self, frame: f64) -> f64 {
        let tick = self.table.map().tick(frame, Self::rate());
        self.table.map().bpm(tick)
    }
    fn knots(&self) -> Vec<f64> {
        self.table
            .segments()
            .iter()
            .filter(|s| s.tick > 0)
            .map(|s| self.table.map().frame(s.tick as f64, Self::rate()))
            .collect()
    }
    fn bars(&self) -> Vec<BarPoint> {
        self.bars.clone()
    }
}

pub fn bar(quarter: f64, numerator: u32, denominator: u32) -> BarPoint {
    BarPoint {
        quarter,
        numerator,
        denominator,
    }
}

pub fn offline() -> ActivateConfig {
    ActivateConfig {
        sample_rate: f64::from(RATE),
        frames: 64,
        mode: RunMode::Offline,
    }
}

/// An instance bound to the document that the test drives: the playback renderer, or the editor
/// with every role. Dropped before the document.
pub struct Bound {
    pub instance: Box<dyn PluginInstance>,
    processor: Option<Box<dyn PluginProcessor>>,
    _manager: ManagerEnd,
    _guard: BindGuard,
}

impl Bound {
    pub fn new(rig: &Rig, doc: &DocumentController, assigned: AraRoles) -> Self {
        let (instance, manager, guard) = instance(rig, doc, assigned);
        Self {
            instance,
            processor: None,
            _manager: manager,
            _guard: guard,
        }
    }

    /// Makes the renderer render exactly one region of the document, activates the instance for
    /// offline processing, renders the job, and deactivates it again.
    pub fn render(
        &mut self,
        doc: &DocumentController,
        region: RegionId,
        job: &RenderJob<'_>,
    ) -> Result<Patch, RenderError> {
        let handle = doc.region_handle(region).expect("a region of the document");
        self.instance
            .ara_set_playback_regions(&[handle])
            .expect("the renderer takes its region");
        let mut processor = self.instance.activate(&offline()).expect("activates");
        let patch = render_patch(&mut *processor, job, &mut |_, _| true);
        self.instance.deactivate(processor);
        patch
    }

    /// Activates the instance and keeps its processor, for `edit`.
    pub fn activate(&mut self) {
        let mut processor = self.instance.activate(&offline()).expect("activates");
        // A format that asks for it (CLAP) needs processing started before the first block.
        assert!(processor.start_processing(), "processing starts");
        self.processor = Some(processor);
    }

    /// Processes one block of silence with the events given.
    pub fn block(&mut self, events: &[PluginEvent]) {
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
        assert!(matches!(
            status,
            ProcessStatus::Continue | ProcessStatus::ContinueIfNotQuiet | ProcessStatus::Tail
        ));
    }

    /// Makes an edit in the plug-in the way its editor does: the span, the gain (in thousandths)
    /// and the inversion are set, then the trigger rises. Returns once the plug-in has told the
    /// document, from `notifyModelUpdates`, which modifications changed.
    pub fn edit(
        &mut self,
        doc: &mut DocumentController,
        span: (u64, u64),
        gain_milli: u32,
        flip: bool,
        modifications: &[u64],
    ) -> Vec<AraEvent> {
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
        poll_until(doc, "the plug-in to report the edit", |events| {
            modifications.iter().all(|m| {
                events.iter().any(|e| {
                    matches!(e, AraEvent::ModificationChanged { modification, .. } if modification.0 == *m)
                })
            })
        })
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        if let Some(p) = self.processor.take() {
            self.instance.deactivate(p);
        }
    }
}

/// The samples of a source file, a stretch of every channel.
pub fn span(file: &[Vec<f32>], range: std::ops::Range<usize>) -> Vec<Vec<f32>> {
    file.iter().map(|c| c[range.clone()].to_vec()).collect()
}

/// True when two sets of channels are the same bits.
pub fn same_bits(a: &[Vec<f32>], b: &[Vec<f32>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits())
        })
}

// ----- a document with clips: the bed of the render and archive tests ----------------------------

use atomik_test_ara_core::{Edit, UNITY_Q15, reference};
use std::ops::Range;

/// The regions of the bed: `(id, modification, sequence, source start, frames, song frame)`.
/// Region 1 starts at frame 0, 2 at an odd frame, 3 after the tempo step, 4 inside the ramp (at
/// an odd frame too), 5 is the mono one.
pub fn bed_regions(song: &Song) -> Vec<(u64, u64, u64, u64, u64, u64)> {
    vec![
        (1, 1, 1, 0, 6_000, 0),
        (2, 1, 1, 6_001, 5_000, 10_001),
        (3, 1, 1, 11_001, 4_000, song.frame_of_quarter(20.0) + 1),
        (4, 1, 1, 15_001, 4_000, song.frame_of_quarter(40.0) + 7),
        (5, 2, 2, 0, 12_000, 123_457),
    ]
}

/// How a bed starts: a graph made from nothing, or one restored from an archive.
pub enum Start<'a> {
    Fresh,
    Restore { archive: &'a [u8], id: &'a str },
}

/// One document of the ARA test plugin with the clips of [`bed_regions`], an editor instance
/// and a playback renderer, all bound to it. Fields drop in the order the interface needs: the
/// instances first, then the document, then the host.
pub struct Bed {
    pub editor: Bound,
    pub renderer: Bound,
    pub doc: DocumentController,
    pub host: Rc<AraHost>,
    pub song: Song,
    pub graph: GraphSpec,
}

impl Bed {
    pub fn graph_for(song: &Song) -> GraphSpec {
        let end = song.frame_of_quarter(64.0);
        let mut g = GraphSpec {
            name: "Song".into(),
            context: Some(song.context(end)),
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
        for (id, m, s, start, frames, at) in bed_regions(song) {
            g.regions.insert(
                RegionId(id),
                RegionSpec {
                    modification: ModificationId(m),
                    sequence: SequenceId(s),
                    mod_start: start,
                    frames,
                    play_start: at,
                    name: format!("Clip {id}"),
                    color: None,
                },
            );
        }
        g
    }

    pub fn open(rig: &Rig, song: Song, start: Start<'_>) -> Self {
        let (host, mut doc) = open_document(rig, "Atomik Test ARA", files());
        let graph = Self::graph_for(&song);
        match start {
            Start::Fresh => {
                go(&mut doc, &graph);
            }
            Start::Restore { archive, id } => {
                let ops = plan(doc.graph(), &graph);
                doc.restore(&ops, archive, id)
                    .unwrap_or_else(|e| panic!("the restore: {e}"));
            }
        }
        doc.set_access(SourceId(1), true).unwrap();
        doc.set_access(SourceId(2), true).unwrap();
        let renderer = Bound::new(rig, &doc, AraRoles::PLAYBACK);
        let mut editor = Bound::new(rig, &doc, AraRoles::ALL);
        editor.activate();
        Self {
            editor,
            renderer,
            doc,
            host,
            song,
            graph,
        }
    }

    /// The job that renders a range (the whole span by default) of a region.
    pub fn job<'a>(
        graph: &GraphSpec,
        song: &'a Song,
        region: u64,
        range: Option<Range<u64>>,
    ) -> RenderJob<'a> {
        let r = &graph.regions[&RegionId(region)];
        let source = graph.modifications[&r.modification].source;
        RenderJob {
            song_start: r.play_start,
            source_offset: r.mod_start,
            range: range.unwrap_or(r.mod_start..r.mod_start + r.frames),
            channels: usize::from(graph.sources[&source].channels),
            rate: RATE,
            tempo: song,
        }
    }

    pub fn render(&mut self, region: u64, range: Option<Range<u64>>) -> Patch {
        let job = Self::job(&self.graph, &self.song, region, range);
        self.renderer
            .render(&self.doc, RegionId(region), &job)
            .expect("the render")
    }

    /// The edit the editor makes: the span, the gain in thousandths and the inversion, on every
    /// modification.
    pub fn edit(&mut self, span: (u64, u64), gain_milli: u32, flip: bool) {
        self.editor
            .edit(&mut self.doc, span, gain_milli, flip, &[1, 2]);
    }

    /// What the plug-in must render for a region with `edits`: the reference over the whole
    /// source, cut to the range (one channel for the mono source). The plug-in adds the output
    /// of each region into a silent block, so a negative zero (an inverted zero sample) leaves it
    /// as a positive zero; the reference is given the same sign.
    pub fn expected(
        &self,
        region: u64,
        range: Option<Range<u64>>,
        edits: &[Edit],
    ) -> Vec<Vec<f32>> {
        let r = &self.graph.regions[&RegionId(region)];
        let range = range.unwrap_or(r.mod_start..r.mod_start + r.frames);
        let mono = self.graph.modifications[&r.modification].source == SourceId(2);
        let file = if mono {
            ramp(12_000, 1)
        } else {
            ramp(20_000, 2)
        };
        file.iter()
            .map(|c| {
                reference(edits, c)[range.start as usize..range.end as usize]
                    .iter()
                    .map(|s| s + 0.0)
                    .collect()
            })
            .collect()
    }
}

/// The edit a bed test makes with `Bed::edit`, as the plug-in holds it.
pub fn edit_of(span: (u64, u64), gain_milli: u32, flip: bool) -> Edit {
    Edit {
        start: span.0,
        end: span.1,
        gain_q15: gain_milli * UNITY_Q15 / 1000,
        flip,
    }
}
