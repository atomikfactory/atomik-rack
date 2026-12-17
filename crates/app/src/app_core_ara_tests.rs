//! ARA sessions in the app core (see `app_core_ara.rs`): the state machine, the graph that follows
//! the song, archive capture and save, a missing plugin, a crashed or hung one, the undo history's
//! hold on an edit, recovery and the relinked source.
//!
//! The documents are the real ones of the in-repo ARA test plugin (in this process) wherever the
//! plugin's own behaviour matters, and a scripted stand-in where the test must decide when an answer
//! arrives or when the process ends.
// Justification: the tests wait for the plugin library against the wall clock, with generous
// bounds; nothing here is in a signal path.
#![allow(clippy::disallowed_methods)]

use super::*;
use crate::offline_sink::OfflineSink;
use crate::plugin_test_support::*;
use atomik_audio_file::{AudioData, write_wav_f32};
use atomik_core::PPQ;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::ara::AraSessionInfo;
use atomik_model::{AraCommand, ClipContent, ClipId, Command, SongCommand, empty_doc};
use atomik_plugin_ara::{
    ApplyOutcome, AraAnswer, AraDocument, AraError, AraEvent, AraOpenConfig, AraOpener, AraOpening,
    CallId, GraphOp, GraphSpec, ModificationId, RegionId, SourceOpener, apply_ops,
};
use atomik_plugin_host::{AraDocumentId, AraInfo, PluginEvent, PluginEventKind};
use atomik_test_ara_core::instance::params;
use atomik_ui::ImportTarget;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const PKG_ARA: &str = "atomik-test-vst3-ara";
const PKG_ARA_CLAP: &str = "atomik-test-clap-ara";
const RATE: u32 = 48_000;
/// The most a test waits for the plugin library: generous, free when the machine is idle.
const BOUND: Duration = Duration::from_secs(60);

struct Tmp(PathBuf);

impl Tmp {
    fn new(tag: &str) -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("atomik-app-ara-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ara_core() -> AppCore<OfflineSink> {
    ara_core_of(PKG_ARA)
}

/// A core whose plugins are the test plugin library `package` (VST3 or CLAP) only.
fn ara_core_of(package: &str) -> AppCore<OfflineSink> {
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    core.configure_plugins(config(true, &[package]));
    core
}

/// A stereo file of `frames` frames that is not silent; two names give two different files.
fn stereo(dir: &Tmp, name: &str, frames: usize) -> PathBuf {
    let seed: usize = name.bytes().map(usize::from).sum();
    let data: Vec<Vec<f32>> = (0..2)
        .map(|c| {
            (0..frames)
                .map(|i| ((i * 7 + c + seed) % 1000) as f32 / 1000.0 - 0.5)
                .collect()
        })
        .collect();
    let path = dir.path(name);
    write_wav_f32(&path, &AudioData::new(RATE, data).unwrap()).unwrap();
    path
}

/// Imports `names` as audio clips on tracks of their own and returns the clips.
fn song(core: &mut AppCore<OfflineSink>, dir: &Tmp, names: &[&str]) -> Vec<ClipId> {
    let paths: Vec<PathBuf> = names.iter().map(|n| stereo(dir, n, 20_000)).collect();
    core.import_audio(paths, ImportTarget::NewTracks, 0);
    core.wait_background();
    assert!(
        core.last_rejection().is_none(),
        "{:?}",
        core.last_rejection()
    );
    core.doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .collect()
}

/// The test plugin's reference in the catalog.
fn ara_plugin(core: &AppCore<OfflineSink>) -> PluginRef {
    named(core, "Atomik Test ARA")
}

fn named(core: &AppCore<OfflineSink>, name: &str) -> PluginRef {
    core.plugin_catalog()
        .entries()
        .iter()
        .find(|e| e.name == name && e.ara.is_some())
        .unwrap_or_else(|| panic!("{name} is in the catalog with an ARA side"))
        .plugin
        .clone()
}

fn session_info(core: &AppCore<OfflineSink>, plugin: &PluginRef) -> AraSessionInfo {
    let entry = core.plugin_catalog().entry(plugin).unwrap();
    let a = entry.ara.as_ref().unwrap();
    AraSessionInfo {
        name: a.name.clone(),
        vendor: a.vendor.clone(),
        version: a.version.clone(),
        url: a.url.clone(),
        archive_id: a.archive_id.clone(),
    }
}

fn attach(core: &mut AppCore<OfflineSink>, clips: &[ClipId], plugin: &PluginRef) {
    let info = session_info(core, plugin);
    core.apply_command(Command::Ara(AraCommand::Attach {
        clips: clips.to_vec(),
        plugin: plugin.clone(),
        info,
    }))
    .unwrap();
}

/// Runs frames until `done` holds, failing the test with `what` after [`BOUND`].
fn until(
    core: &mut AppCore<OfflineSink>,
    what: &str,
    mut done: impl FnMut(&mut AppCore<OfflineSink>) -> bool,
) {
    let started = Instant::now();
    while !done(core) {
        assert!(started.elapsed() < BOUND, "gave up waiting for: {what}");
        tick(core, 0.25);
        core.frame();
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn ready(core: &mut AppCore<OfflineSink>, plugin: &PluginRef) {
    until(core, "the session to be ready", |c| {
        c.ara_session_state(plugin) == Some(AraSessionState::Ready)
    });
}

fn audio_of(core: &AppCore<OfflineSink>, id: ClipId) -> atomik_model::AudioClipContent {
    match &core.doc().song.clip(id).unwrap().2.content {
        ClipContent::Audio(a) => a.clone(),
        _ => panic!("not an audio clip"),
    }
}

/// The edit a clip points at.
fn edit_of(core: &AppCore<OfflineSink>, id: ClipId) -> atomik_model::ara::AraEditId {
    audio_of(core, id).ara.expect("the clip has an ARA edit")
}

fn bundle_files(
    core: &AppCore<OfflineSink>,
    folder: &str,
) -> Vec<(String, std::time::SystemTime, u64)> {
    let root = core.bundle_root().expect("a bundle").join(folder);
    let mut out: Vec<_> = std::fs::read_dir(root)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_file())
                .map(|e| {
                    let m = e.metadata().unwrap();
                    (
                        e.file_name().to_string_lossy().into_owned(),
                        m.modified().unwrap(),
                        m.len(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

/// Saves to `file` (the project file goes into its own folder) and returns where it is.
fn save_as(core: &mut AppCore<OfflineSink>, file: &Path) -> PathBuf {
    core.save_as_interactive(file).unwrap();
    core.settle_save();
    assert!(
        core.last_rejection().is_none(),
        "{:?}",
        core.last_rejection()
    );
    core.file.clone().expect("the project has a file now")
}

// ------------------------------------------------------------------ the editor of the plugin

/// The plugin's editor, opened through the app core as the menu command will: the editor
/// instance bound to the document, run by the monitor thread. A test makes the edit the editor
/// would make by queueing its parameter changes, one list for each block.
struct Editor {
    plugin: PluginRef,
}

impl Editor {
    fn open(core: &mut AppCore<OfflineSink>, plugin: &PluginRef) -> Self {
        let edit = core
            .doc()
            .ara
            .edits
            .iter()
            .find(|(_, e)| &e.plugin == plugin)
            .map(|(id, _)| *id)
            .expect("the plugin has an edit");
        assert!(core.ara_open_editor(AraEditorTarget::Edit(edit)));
        let started = Instant::now();
        while !core.ara_monitor_running(plugin) {
            assert!(started.elapsed() < BOUND, "the editor never ran");
            tick(core, 0.01);
            core.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
        Self {
            plugin: plugin.clone(),
        }
    }

    /// The edit the plugin's editor makes: the span, the gain in thousandths and the inversion
    /// are set, then the trigger rises. Returns when the editor's thread has taken it, so that
    /// the plugin reports it at the next poll (the frame clock is the test's own).
    fn edit(
        &mut self,
        core: &mut AppCore<OfflineSink>,
        span: (u64, u64),
        gain_milli: u32,
        flip: bool,
    ) {
        let param = |id: u32, value: f64| PluginEvent {
            offset: 0,
            kind: PluginEventKind::Param { id, value },
        };
        self.send(
            core,
            vec![
                param(params::SEL_START, span.0 as f64),
                param(params::SEL_END, span.1 as f64),
                param(params::GAIN, f64::from(gain_milli)),
                param(params::FLIP, if flip { 1.0 } else { 0.0 }),
                param(params::APPLY_ALL, 0.0),
            ],
        );
        self.send(core, vec![param(params::APPLY_ALL, 1.0)]);
        self.settle(core);
    }

    /// Queues the events of one block.
    fn send(&mut self, core: &mut AppCore<OfflineSink>, block: Vec<PluginEvent>) {
        assert!(core.ara_editor_send(&self.plugin, block), "the editor runs");
    }

    /// Waits (the wall clock, no frames) until the editor's thread has processed what was queued.
    fn settle(&mut self, core: &AppCore<OfflineSink>) {
        let started = Instant::now();
        while core.ara_editor_pending(&self.plugin) > 0 {
            assert!(
                started.elapsed() < BOUND,
                "the editor never took its events"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        let seen = core.ara_monitor_blocks(&self.plugin).unwrap_or(0);
        while core.ara_monitor_blocks(&self.plugin).unwrap_or(0) <= seen {
            assert!(started.elapsed() < BOUND, "the editor stopped");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The editor closes: the window, the thread and the sound go; the instance stays idle.
    fn close(self, core: &mut AppCore<OfflineSink>) {
        core.ara_close_editor(&self.plugin);
        let started = Instant::now();
        while core.ara_monitor_running(&self.plugin) {
            assert!(started.elapsed() < BOUND, "the editor never stopped");
            tick(core, 0.01);
            core.frame();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

// ------------------------------------------------------------------ a scripted document

/// What a test tells the stand-in document to do, and what it saw.
#[derive(Default)]
struct Script {
    /// The process ended: every call fails and the document is lost.
    lost: Option<String>,
    /// The plugin is alive but does not answer: the call it is stuck on.
    hung: Option<String>,
    /// An archive request is not answered while this is set.
    hold_store: bool,
    /// The restore fails with this (the process ended inside it when `lost` is set instead).
    fail_restore: Option<AraError>,
    /// The archive a store answers.
    archive: Vec<u8>,
    /// What the plugin reports at the next poll.
    events: Vec<AraEvent>,
    stores: u32,
    restores: Vec<Vec<u8>>,
    applies: Vec<Vec<GraphOp>>,
    access: Vec<(u64, bool)>,
    closed: bool,
    /// The document hands out handles for the regions and sequences of its graph, as a document
    /// in another process does (the default: none, so no render job can start).
    handles: bool,
}

type Shared = Rc<RefCell<Script>>;

enum Waiting {
    /// An archive request: the archive the plugin held when it was asked.
    Store(Vec<u8>),
    Done(Result<AraAnswer, AraError>),
}

struct Fake {
    script: Shared,
    graph: GraphSpec,
    info: AraInfo,
    calls: BTreeMap<CallId, Waiting>,
    next: u64,
}

impl Fake {
    fn new(script: &Shared, info: AraInfo) -> Self {
        Self {
            script: Rc::clone(script),
            graph: GraphSpec::default(),
            info,
            calls: BTreeMap::new(),
            next: 1,
        }
    }

    fn put(&mut self, w: Waiting) -> CallId {
        let id = CallId(self.next);
        self.next += 1;
        self.calls.insert(id, w);
        id
    }

    fn lost_error(&self) -> Option<AraError> {
        self.script.borrow().lost.clone().map(AraError::Lost)
    }
}

impl AraDocument for Fake {
    fn info(&self) -> &AraInfo {
        &self.info
    }
    fn id(&self) -> AraDocumentId {
        AraDocumentId(7)
    }
    fn generation(&self) -> u32 {
        0x0002_0003
    }
    fn graph(&self) -> &GraphSpec {
        &self.graph
    }
    fn region_handle(&self, region: RegionId) -> Option<atomik_plugin_host::AraRegionRef> {
        (self.script.borrow().handles && self.graph.regions.contains_key(&region))
            .then_some(atomik_plugin_host::AraRegionRef(region.0 as usize))
    }
    fn sequence_handle(
        &self,
        sequence: atomik_plugin_ara::SequenceId,
    ) -> Option<atomik_plugin_host::AraSequenceRef> {
        (self.script.borrow().handles && self.graph.sequences.contains_key(&sequence))
            .then_some(atomik_plugin_host::AraSequenceRef(sequence.0 as usize))
    }
    fn begin_apply(&mut self, ops: Vec<GraphOp>) -> CallId {
        let answer = if let Some(e) = self.lost_error() {
            Err(e)
        } else {
            match apply_ops(&self.graph, &ops) {
                Ok(g) => {
                    self.graph = g;
                    self.script.borrow_mut().applies.push(ops);
                    Ok(AraAnswer::Applied(ApplyOutcome::default()))
                }
                Err(e) => Err(AraError::Graph(e)),
            }
        };
        self.put(Waiting::Done(answer))
    }
    fn begin_set_access(&mut self, source: atomik_plugin_ara::SourceId, on: bool) -> CallId {
        self.script.borrow_mut().access.push((source.0, on));
        let answer = self.lost_error().map_or(Ok(AraAnswer::Done), Err);
        self.put(Waiting::Done(answer))
    }
    fn begin_store(&mut self) -> CallId {
        self.script.borrow_mut().stores += 1;
        let held = self.script.borrow().archive.clone();
        self.put(Waiting::Store(held))
    }
    fn begin_restore(&mut self, ops: Vec<GraphOp>, archive: Vec<u8>, _: String) -> CallId {
        let failure = {
            let s = self.script.borrow();
            s.lost
                .clone()
                .map(AraError::Lost)
                .or_else(|| s.fail_restore.clone())
        };
        let answer = match failure {
            Some(e) => Err(e),
            None => match apply_ops(&self.graph, &ops) {
                Ok(g) => {
                    self.graph = g;
                    self.script.borrow_mut().restores.push(archive);
                    Ok(AraAnswer::Applied(ApplyOutcome::default()))
                }
                Err(e) => Err(AraError::Graph(e)),
            },
        };
        self.put(Waiting::Done(answer))
    }
    fn begin_preserving(&mut self, _: ModificationId) -> CallId {
        self.put(Waiting::Done(Ok(AraAnswer::Preserving(None))))
    }
    fn begin_request_analysis(&mut self, _: atomik_plugin_ara::SourceId) -> CallId {
        self.put(Waiting::Done(Ok(AraAnswer::Done)))
    }
    fn begin_close(&mut self) -> CallId {
        self.script.borrow_mut().closed = true;
        self.put(Waiting::Done(Ok(AraAnswer::Done)))
    }
    fn poll_call(&mut self, id: CallId) -> Option<Result<AraAnswer, AraError>> {
        if let Some(e) = self.lost_error() {
            self.calls.remove(&id)?;
            return Some(Err(e));
        }
        let held = self.script.borrow().hold_store || self.script.borrow().hung.is_some();
        match self.calls.get(&id)? {
            Waiting::Store(_) if held => None,
            _ => match self.calls.remove(&id)? {
                Waiting::Store(bytes) => Some(Ok(AraAnswer::Archive(bytes))),
                Waiting::Done(answer) => Some(answer),
            },
        }
    }
    fn poll(&mut self) -> Vec<AraEvent> {
        std::mem::take(&mut self.script.borrow_mut().events)
    }
    fn is_lost(&self) -> bool {
        self.script.borrow().lost.is_some()
    }
    fn lost_reason(&self) -> Option<String> {
        self.script.borrow().lost.clone()
    }
    fn not_responding(&self) -> Option<String> {
        self.script.borrow().hung.clone()
    }
}

/// The test adapter of the seam: a backend that opens the scripted document of the next script.
/// What the fake opens a document with: the plugin asked for gives the document.
type OpenScript = Box<dyn FnMut(&PluginRef) -> Result<Box<dyn AraDocument>, AraError>>;

struct FakeAraOpener {
    open: RefCell<OpenScript>,
}

impl AraOpener for FakeAraOpener {
    fn begin_open(
        &self,
        plugin: &PluginRef,
        _config: &AraOpenConfig,
        _files: Arc<dyn SourceOpener>,
    ) -> Result<AraOpening, AraError> {
        (self.open.borrow_mut())(plugin).map(AraOpening::Ready)
    }
}

/// Makes every document the app opens the scripted one. Each document the app opens gets its own
/// script from `scripts` (the last is used again when the list runs out).
fn script_documents(core: &mut AppCore<OfflineSink>, scripts: Vec<Shared>) {
    let info = {
        let plugin = ara_plugin(core);
        (**core
            .plugin_catalog()
            .entry(&plugin)
            .unwrap()
            .ara
            .as_ref()
            .unwrap())
        .clone()
    };
    let opened = Rc::new(RefCell::new(0usize));
    let opener = Rc::new(FakeAraOpener {
        open: RefCell::new(Box::new(move |_| {
            let mut n = opened.borrow_mut();
            let script = scripts[(*n).min(scripts.len() - 1)].clone();
            *n += 1;
            let doc: Box<dyn AraDocument> = Box::new(Fake::new(&script, info.clone()));
            Ok(doc)
        })),
    });
    for format in [PluginFormat::Clap, PluginFormat::Vst3] {
        core.plugin_host().set_ara_opener(format, opener.clone());
    }
}

fn script() -> Shared {
    Rc::new(RefCell::new(Script {
        archive: b"archive one".to_vec(),
        ..Script::default()
    }))
}

// ------------------------------------------------------------------ the graph follows the song

#[test]
fn attaching_clips_starts_a_session_that_sends_the_graph_and_turns_sample_access_on() {
    attaching_clips_starts_a_session(PKG_ARA);
}

#[test]
fn attaching_clips_to_a_clap_plugin_starts_a_session_that_sends_the_graph_and_turns_sample_access_on()
 {
    attaching_clips_starts_a_session(PKG_ARA_CLAP);
}

fn attaching_clips_starts_a_session(package: &str) {
    let t = Tmp::new("graph");
    let mut core = ara_core_of(package);
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    assert_eq!(
        core.ara_session_state(&plugin),
        None,
        "no session before an edit"
    );
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);

    let graph = core
        .ara_graph(&plugin)
        .expect("the plugin's document")
        .clone();
    assert_eq!(graph.sequences.len(), 2, "one sequence per track");
    assert_eq!(graph.sources.len(), 2, "one source per file");
    assert_eq!(graph.modifications.len(), 2);
    assert_eq!(graph.regions.len(), 2);
    assert!(graph.context.is_some(), "the song's time is told");
    for clip in &clips {
        let region = graph
            .regions
            .get(&RegionId(clip.0))
            .expect("a region per clip");
        assert_eq!(region.modification, ModificationId(edit_of(&core, *clip).0));
        assert_eq!(region.frames, 20_000, "the clip plays its whole file");
        assert_eq!(region.play_start, 0);
    }
    let stats = core.ara_stats(&plugin).unwrap();
    assert_eq!(stats.starts, 1);
    assert!(stats.cycles >= 1, "{stats:?}");
    assert_eq!(stats.access_changes, 2, "access is on for each source");
    assert_eq!(graph.sources.values().filter(|s| !s.dormant).count(), 2);
}

#[test]
fn a_moved_clip_reaches_the_plugin_as_one_edit_cycle_and_an_undo_takes_it_back() {
    let t = Tmp::new("move");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let before = core.ara_stats(&plugin).unwrap().cycles;

    let clip = core.doc().song.clip(clips[0]).unwrap().2.clone();
    core.apply_command(Command::Song(SongCommand::SetClipGeometry {
        id: clips[0],
        start: clip.start + 4 * PPQ,
        length: clip.length,
        offset: clip.offset,
        loop_length: clip.loop_length,
        muted: false,
        merge: None,
    }))
    .unwrap();
    let moved = core.ara_graph(&plugin).unwrap().regions[&RegionId(clips[0].0)].play_start;
    assert_eq!(moved, 4 * 24_000, "four quarter notes at 120 BPM");
    assert_eq!(core.ara_stats(&plugin).unwrap().cycles, before + 1);

    assert!(core.undo());
    let back = core.ara_graph(&plugin).unwrap().regions[&RegionId(clips[0].0)].play_start;
    assert_eq!(back, 0);
}

#[test]
fn a_session_that_is_not_ready_keeps_the_graph_unsent_and_reload_sends_everything() {
    let t = Tmp::new("unsent");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let first = script();
    let second = script();
    script_documents(&mut core, vec![first.clone(), second.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert_eq!(first.borrow().applies.len(), 1);

    first.borrow_mut().lost = Some("the plugin's process ended: exit code 1".into());
    core.frame();
    assert!(matches!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Crashed(_))
    ));
    // The song changes while the plugin is down: nothing goes out.
    let clip = core.doc().song.clip(clips[0]).unwrap().2.clone();
    core.apply_command(Command::Song(SongCommand::SetClipGeometry {
        id: clips[0],
        start: clip.start + PPQ,
        length: clip.length,
        offset: clip.offset,
        loop_length: None,
        muted: false,
        merge: None,
    }))
    .unwrap();
    assert_eq!(
        first.borrow().applies.len(),
        1,
        "a lost document gets nothing"
    );
    assert!(second.borrow().applies.is_empty());

    assert!(core.ara_reload(&plugin));
    ready(&mut core, &plugin);
    let sent: Vec<GraphOp> = second.borrow().applies.concat();
    let region = sent
        .iter()
        .find_map(|op| match op {
            GraphOp::PutRegion { spec, .. } => Some(spec.clone()),
            _ => None,
        })
        .expect("the whole graph goes out again");
    assert_eq!(
        region.play_start, 24_000,
        "the graph is the song's as it is now"
    );
}

// ------------------------------------------------------------------ renders and the archive

/// Gives the edit of `clip` a saved render of `gain` times its source, as the render stage would
/// (the file goes into the bundle, the asset is registered, the render recorded at generation
/// `generation`). Returns the render's asset.
fn save_render(
    core: &mut AppCore<OfflineSink>,
    clip: ClipId,
    gain: f32,
    generation: u64,
) -> String {
    let edit = edit_of(core, clip);
    let source = core.doc().ara.edits[&edit].asset.clone();
    let mut bundle = core.import_bundle().expect("a bundle");
    let mut data = bundle.load(&source).expect("the source");
    for channel in &mut data.channels {
        for s in channel {
            *s *= gain;
        }
    }
    let info = bundle
        .add_recording(&data, "render")
        .expect("the render is written");
    core.apply_command(Command::RegisterAsset {
        hash: info.hash.clone(),
        meta: atomik_model::AssetMeta {
            channels: info.channels,
            sample_rate: info.sample_rate,
            frames: info.frames,
            original_name: info.original_name.clone(),
        },
    })
    .unwrap();
    core.apply_command(Command::Ara(AraCommand::SyncRender {
        edit,
        render: Some(atomik_model::ara::AraRender {
            asset: info.hash.clone(),
            start: 0,
            frames: info.frames,
            generation,
        }),
    }))
    .unwrap();
    info.hash
}

/// What the project plays from the start, bounced from its document and bundle: the clips of an
/// ARA edit play the saved render, and no plugin takes part.
fn played(core: &AppCore<OfflineSink>) -> Vec<Vec<f32>> {
    atomik_render::project::render_doc_in(
        core.doc(),
        &default_registry(),
        &atomik_render::project::ProjectOptions::default(),
        core.bundle_root(),
    )
    .expect("the project bounces")
    .channels
}

fn same_bits(a: &[Vec<f32>], b: &[Vec<f32>]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| p.to_bits() == q.to_bits())
        })
}

fn archive_of(core: &AppCore<OfflineSink>, plugin: &PluginRef) -> atomik_model::ara::AraBlob {
    core.doc()
        .ara
        .session(plugin)
        .and_then(|s| s.archive.clone())
        .expect("the project holds an archive")
}

#[test]
fn a_save_keeps_the_archive_in_the_bundle_and_a_second_save_writes_no_file() {
    let t = Tmp::new("save");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert!(
        core.doc().ara.session(&plugin).unwrap().archive.is_none(),
        "nothing captured yet"
    );

    let file = save_as(&mut core, &t.path("song.atomik"));
    let blob = archive_of(&core, &plugin);
    let _ = file;
    let root = core.bundle_root().unwrap().to_path_buf();
    assert!(
        root.join("Ara")
            .join(format!("{}.ara", blob.hash))
            .is_file(),
        "the archive is a file of the bundle"
    );
    assert_eq!(bundle_files(&core, "Ara").len(), 1, "nothing else in Ara");
    assert_eq!(
        bundle_files(&core, "Audio").len(),
        2,
        "the two files of the song, nothing orphaned"
    );
    let (ara, audio) = (bundle_files(&core, "Ara"), bundle_files(&core, "Audio"));
    let stats = core.ara_stats(&plugin).unwrap();

    std::thread::sleep(Duration::from_millis(30));
    core.save_interactive().unwrap();
    core.settle_save();
    assert_eq!(archive_of(&core, &plugin), blob, "the same archive");
    assert_eq!(
        bundle_files(&core, "Ara"),
        ara,
        "no archive file was written again"
    );
    assert_eq!(
        bundle_files(&core, "Audio"),
        audio,
        "no audio file was written again"
    );
    assert_eq!(
        core.ara_stats(&plugin).unwrap().archives,
        stats.archives,
        "the project's archive did not change"
    );
}

#[test]
fn reopening_restores_the_archive_and_the_project_plays_the_same_bits_with_or_without_the_plugin() {
    let t = Tmp::new("reopen");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    save_render(&mut core, clips[0], 0.5, 0);
    let file = save_as(&mut core, &t.path("song.atomik"));
    let heard = played(&core);
    assert!(
        heard.iter().flatten().any(|s| s.abs() > 0.0),
        "the song makes sound"
    );
    drop(core);

    // Without the plugin: the clips play the render, the session is missing.
    let mut off = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    off.configure_plugins(config(false, &[PKG_ARA]));
    off.open(&file).unwrap();
    off.wait_background();
    assert_eq!(
        off.ara_session_state(&plugin),
        Some(AraSessionState::Missing)
    );
    let without = played(&off);
    drop(off);

    // With it: the archive is restored, the sound is the same bits.
    let mut with = ara_core();
    with.open(&file).unwrap();
    with.wait_background();
    ready(&mut with, &plugin);
    let stats = with.ara_stats(&plugin).unwrap();
    assert_eq!(stats.restores, 1, "the saved archive was restored");
    let after = played(&with);
    assert!(
        same_bits(&heard, &without),
        "the render plays the same before the plugin loads"
    );
    assert!(same_bits(&heard, &after), "and after");
}

// ------------------------------------------------------------------ a plugin that is not there

fn saved_project(t: &Tmp, plugin_name: &str) -> (PathBuf, PluginRef, atomik_model::ara::AraBlob) {
    let mut core = ara_core();
    let clips = song(&mut core, t, &["a.wav"]);
    let plugin = named(&core, plugin_name);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let file = save_as(&mut core, &t.path("song.atomik"));
    let blob = archive_of(&core, &plugin);
    (file, plugin, blob)
}

fn blob_bytes(file: &Path, blob: &atomik_model::ara::AraBlob) -> Vec<u8> {
    let root = atomik_render::bundle::existing_bundle_root(file).expect("the bundle");
    std::fs::read(root.join("Ara").join(format!("{}.ara", blob.hash))).expect("the archive file")
}

#[test]
fn a_missing_plugin_keeps_the_archive_byte_for_byte_and_the_session_returns_after_a_rescan() {
    let t = Tmp::new("missing");
    let (file, plugin, blob) = saved_project(&t, "Atomik Test ARA");
    let bytes = blob_bytes(&file, &blob);

    // Plugins off (safe mode), plugin disabled, plugin quarantined: each leaves the session
    // missing with the archive untouched through a save.
    for how in ["off", "disabled", "quarantined"] {
        let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
        let mut c = config(how != "off", &[PKG_ARA]);
        if how == "disabled" {
            c.settings.disabled.insert(plugin.type_id());
        }
        core.configure_plugins(c);
        if how == "quarantined" {
            while !core.plugins.user.record_failure(&plugin.type_id()) {}
            core.refresh_plugin_catalog();
        }
        core.open(&file).unwrap();
        core.wait_background();
        assert_eq!(
            core.ara_session_state(&plugin),
            Some(AraSessionState::Missing),
            "{how}"
        );
        core.save_interactive().unwrap();
        core.settle_save();
        assert_eq!(
            archive_of(&core, &plugin),
            blob,
            "{how}: the project keeps its archive"
        );
        assert_eq!(blob_bytes(&file, &blob), bytes, "{how}: byte for byte");
        assert_eq!(
            core.ara_stats(&plugin).unwrap().starts,
            0,
            "{how}: nothing was started"
        );

        // The plugin is installed (again) and the catalogue rescanned: no restart needed.
        match how {
            "quarantined" => {
                core.plugins.user.try_again(&plugin.type_id());
                core.refresh_plugin_catalog();
            }
            _ => core.configure_plugins(config(true, &[PKG_ARA])),
        }
        ready(&mut core, &plugin);
        assert_eq!(
            core.ara_stats(&plugin).unwrap().restores,
            1,
            "{how}: restored"
        );
    }
}

#[test]
fn a_compatible_plugin_stands_in_for_one_that_is_gone() {
    let t = Tmp::new("compatible");
    let (file, legacy, _) = saved_project(&t, "Atomik Test ARA Legacy");

    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    let mut c = config(true, &[PKG_ARA]);
    c.settings.disabled.insert(legacy.type_id());
    core.configure_plugins(c);
    core.open(&file).unwrap();
    core.wait_background();
    let current = named(&core, "Atomik Test ARA");
    ready(&mut core, &legacy);
    assert_eq!(
        core.ara_resolved(&legacy),
        Some(current),
        "the plugin that reads the saved archive id takes over"
    );
    assert_eq!(core.ara_stats(&legacy).unwrap().restores, 1);
}

#[test]
fn a_plugin_that_goes_away_while_the_song_is_open_becomes_missing_and_comes_back() {
    let t = Tmp::new("goes");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let mut c = config(true, &[PKG_ARA]);
    c.settings.disabled.insert(plugin.type_id());
    core.configure_plugins(c);
    assert_eq!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Missing)
    );
    assert!(
        core.doc().ara.session(&plugin).unwrap().archive.is_some(),
        "the plugin handed over what it held before it went"
    );
    core.configure_plugins(config(true, &[PKG_ARA]));
    ready(&mut core, &plugin);
    assert_eq!(core.ara_stats(&plugin).unwrap().starts, 2);
}

// ------------------------------------------------------------------ what the plugin reports

/// The clock the tests give the frames, which only goes forward.
fn tick(core: &mut AppCore<OfflineSink>, seconds: f64) {
    thread_local! {
        static NOW: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    }
    NOW.with(|n| {
        n.set(n.get() + seconds);
        core.plugin_tick(n.get());
    });
}

/// Ticks until the plugin's report of an edit raised the generation of `edit`.
fn wait_touched(core: &mut AppCore<OfflineSink>, edit: atomik_model::ara::AraEditId) {
    let started = Instant::now();
    while core.doc().ara.edits[&edit].generation == 0 {
        assert!(
            started.elapsed() < BOUND,
            "the plugin never reported its edit"
        );
        tick(core, 0.01);
    }
}

#[test]
fn an_edit_in_the_plugin_raises_the_generation_and_the_archive_follows_after_a_quiet_second() {
    let t = Tmp::new("edit");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let render = save_render(&mut core, clips[0], 0.5, 0);
    let edit = edit_of(&core, clips[0]);
    assert!(!core.doc().ara.edits[&edit].render_out_of_date());

    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    assert!(
        core.doc().ara.edits[&edit].render_out_of_date(),
        "the saved render is older than the edit"
    );
    assert_eq!(
        core.doc().ara.edits[&edit].render.as_ref().unwrap().asset,
        render
    );
    assert_eq!(
        core.ara_stats(&plugin).unwrap().stores,
        0,
        "the archive waits for a quiet moment"
    );

    // A quiet second later the archive is asked for, written and recorded.
    tick(&mut core, 2.0);
    let stats = core.ara_stats(&plugin).unwrap();
    assert_eq!(stats.stores, 1);
    assert_eq!(stats.archives, 1);
    let blob = archive_of(&core, &plugin);
    assert!(
        core.bundle_root()
            .unwrap()
            .join("Ara")
            .join(format!("{}.ara", blob.hash))
            .is_file()
    );
    // Nothing changed since: no more requests.
    tick(&mut core, 5.0);
    assert_eq!(core.ara_stats(&plugin).unwrap().stores, 1);
    editor.close(&mut core);
}

#[test]
fn one_archive_request_is_out_at_most_and_a_change_meanwhile_asks_again_when_it_lands() {
    let t = Tmp::new("again");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let s = script();
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);

    s.borrow_mut().hold_store = true;
    s.borrow_mut().events.push(AraEvent::DocumentDataChanged);
    tick(&mut core, 0.1);
    tick(&mut core, 2.0);
    assert_eq!(s.borrow().stores, 1, "asked after the quiet second");
    // It changes again while the request is out: nothing more is asked.
    s.borrow_mut().events.push(AraEvent::DocumentDataChanged);
    tick(&mut core, 2.0);
    tick(&mut core, 2.0);
    assert_eq!(s.borrow().stores, 1, "one request out at most");

    // The answer lands (it is the archive of when it was asked); the change that came meanwhile is
    // asked for as soon as it does, its quiet second having passed, and brings the newer archive.
    s.borrow_mut().archive = b"the second archive".to_vec();
    s.borrow_mut().hold_store = false;
    tick(&mut core, 0.1);
    assert_eq!(s.borrow().stores, 2, "it asks again when the first lands");
    assert_eq!(core.ara_stats(&plugin).unwrap().archives, 2);
    let kept = core
        .bundle_clone()
        .unwrap()
        .read_blob(&archive_of(&core, &plugin).hash)
        .unwrap();
    assert_eq!(kept, b"the second archive".to_vec());
    tick(&mut core, 10.0);
    assert_eq!(s.borrow().stores, 2, "and then rests");
}

// ------------------------------------------------------------------ the undo history

#[test]
fn a_detach_keeps_the_edit_in_the_plugin_for_undo_and_the_history_letting_go_destroys_it() {
    let t = Tmp::new("undo");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav", "b.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    let first = edit_of(&core, clips[0]);
    wait_touched(&mut core, first);
    editor.close(&mut core);
    // What the plugin holds now.
    assert!(core.ara_capture_for_save().is_empty());
    let held = archive_of(&core, &plugin);

    // Detach one clip: its modification is deactivated, not destroyed.
    let detach = Command::Ara(AraCommand::Detach {
        clips: vec![clips[0]],
        keep_sound: false,
    });
    core.apply_command(detach.clone()).unwrap();
    assert!(
        !core.doc().ara.edits.contains_key(&first),
        "the document dropped the edit"
    );
    let graph = core.ara_graph(&plugin).unwrap();
    let modification = graph
        .modifications
        .get(&ModificationId(first.0))
        .expect("still in the plugin");
    assert!(modification.dormant, "deactivated for the history");
    assert!(
        !graph.regions.contains_key(&RegionId(clips[0].0)),
        "its region is gone"
    );

    // Undo: the edit is back with what the plugin held.
    assert!(core.undo());
    let graph = core.ara_graph(&plugin).unwrap();
    assert!(!graph.modifications[&ModificationId(first.0)].dormant);
    assert!(graph.regions.contains_key(&RegionId(clips[0].0)));
    assert!(core.ara_capture_for_save().is_empty());
    assert_eq!(
        archive_of(&core, &plugin),
        held,
        "the plugin kept its edit through the detach"
    );

    // Detach again, then let the history go: the modification is destroyed.
    core.apply_command(detach).unwrap();
    core.document.set_undo_limits(1, 0);
    core.apply_command(Command::SetMasterTune(10.0)).unwrap();
    let graph = core.ara_graph(&plugin).unwrap();
    assert!(
        !graph.modifications.contains_key(&ModificationId(first.0)),
        "nothing can bring the edit back: the plugin destroyed it"
    );
    assert_eq!(
        graph.modifications.len(),
        1,
        "the other clip's edit is untouched"
    );
}

#[test]
fn the_plugins_session_ends_with_its_last_edit_once_the_history_lets_go() {
    let t = Tmp::new("ends");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    core.apply_command(Command::Ara(AraCommand::Detach {
        clips: clips.clone(),
        keep_sound: false,
    }))
    .unwrap();
    assert!(core.doc().ara.session(&plugin).is_none());
    assert!(
        core.ara_session_state(&plugin).is_some(),
        "the history still holds the edit: the session stays"
    );
    core.document.set_undo_limits(1, 0);
    core.apply_command(Command::SetMasterTune(10.0)).unwrap();
    assert_eq!(
        core.ara_session_state(&plugin),
        None,
        "nothing needs the plugin any more"
    );
}

#[test]
fn making_an_edit_unique_makes_the_plugin_clone_the_modification() {
    let t = Tmp::new("unique");
    let mut core = ara_core();
    // The same file twice: two clips, one asset, so one edit shared by both (a split or a
    // duplicate does the same).
    let path = stereo(&t, "same.wav", 20_000);
    core.import_audio(vec![path.clone(), path], ImportTarget::NewTracks, 0);
    core.wait_background();
    let clips: Vec<ClipId> = core
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .collect();
    assert_eq!(clips.len(), 2);
    let plugin = ara_plugin(&core);
    let s = script();
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert_eq!(
        edit_of(&core, clips[0]),
        edit_of(&core, clips[1]),
        "they share the edit"
    );

    core.apply_command(Command::Ara(AraCommand::MakeUnique {
        clips: vec![clips[0]],
    }))
    .unwrap();
    let (old, new) = (edit_of(&core, clips[1]), edit_of(&core, clips[0]));
    assert_ne!(old, new);
    let cloned = s
        .borrow()
        .applies
        .concat()
        .into_iter()
        .find_map(|op| match op {
            GraphOp::CloneModification { id, from, .. } => Some((id, from)),
            _ => None,
        })
        .expect("the plugin was told to clone, not to make a fresh edit");
    assert_eq!(cloned, (ModificationId(new.0), ModificationId(old.0)));
}

// ------------------------------------------------------------------ the process ends or hangs

#[test]
fn a_crashed_process_is_noticed_in_one_poll_the_sound_is_unchanged_and_reload_restores_the_archive()
{
    let t = Tmp::new("crash");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let (first, second) = (script(), script());
    script_documents(&mut core, vec![first.clone(), second.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    save_render(&mut core, clips[0], 0.5, 0);
    assert!(core.ara_capture_for_save().is_empty());
    let held = archive_of(&core, &plugin);
    let before = played(&core);

    // A request is out when the process ends: what it would have said never lands.
    first.borrow_mut().hold_store = true;
    first
        .borrow_mut()
        .events
        .push(AraEvent::DocumentDataChanged);
    tick(&mut core, 0.1);
    tick(&mut core, 2.0);
    assert_eq!(first.borrow().stores, 2, "the save's request and this one");
    first.borrow_mut().archive = b"what the plugin held since".to_vec();
    first.borrow_mut().lost = Some("exit code 3 (access violation)".into());
    core.frame();
    match core.ara_session_state(&plugin) {
        Some(AraSessionState::Crashed(why)) => assert!(why.contains("exit code 3"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert!(
        core.last_rejection().is_some_and(|m| m.contains("reloads")),
        "{:?}",
        core.last_rejection()
    );
    assert!(
        core.ara_graph(&plugin).is_none(),
        "the plugin's side is gone"
    );
    assert_eq!(
        archive_of(&core, &plugin),
        held,
        "nothing lands over the last archive"
    );
    assert!(
        same_bits(&before, &played(&core)),
        "the clips play the same bits"
    );

    assert!(core.ara_reload(&plugin));
    ready(&mut core, &plugin);
    assert_eq!(
        second.borrow().restores,
        vec![b"archive one".to_vec()],
        "the new process restores the last captured archive"
    );
    assert!(!core.ara_reload(&plugin), "nothing to reload while it runs");
    assert!(same_bits(&before, &played(&core)));
}

#[test]
fn a_crash_while_restoring_is_a_failure_that_keeps_the_archive_until_reload() {
    let t = Tmp::new("restore");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let (first, crashing, damaged, good) = (script(), script(), script(), script());
    crashing.borrow_mut().lost = Some("the process ended inside the restore".into());
    damaged.borrow_mut().fail_restore = Some(AraError::Plugin(
        "restoreObjectsFromArchive failed: the archive is damaged".into(),
    ));
    script_documents(
        &mut core,
        vec![first.clone(), crashing, damaged, good.clone()],
    );
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert!(core.ara_capture_for_save().is_empty());
    let held = archive_of(&core, &plugin);
    let bytes = core
        .bundle_clone()
        .unwrap()
        .read_blob(&held.hash)
        .expect("the archive file");

    first.borrow_mut().lost = Some("killed".into());
    core.frame();
    assert!(matches!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Crashed(_))
    ));

    // The process ends inside the restore: FAILED, not CRASHED, and the archive stays.
    assert!(core.ara_reload(&plugin));
    match core.ara_session_state(&plugin) {
        Some(AraSessionState::Failed(why)) => assert!(why.contains("inside the restore"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(archive_of(&core, &plugin), held);
    assert!(
        core.ara_capture_for_save().is_empty(),
        "a failed session is not asked"
    );
    assert_eq!(
        archive_of(&core, &plugin),
        held,
        "nothing is captured over it"
    );

    // The plugin refuses the archive in words: the words are the reason.
    assert!(core.ara_reload(&plugin));
    match core.ara_session_state(&plugin) {
        Some(AraSessionState::Failed(why)) => assert!(why.contains("damaged"), "{why}"),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        core.bundle_clone().unwrap().read_blob(&held.hash).unwrap(),
        bytes,
        "the archive file is untouched"
    );

    // A good restore at last.
    assert!(core.ara_reload(&plugin));
    ready(&mut core, &plugin);
    assert_eq!(good.borrow().restores, vec![bytes]);
}

#[test]
fn a_plugin_that_does_not_answer_is_not_responding_the_frames_run_and_a_save_keeps_the_last_archive()
 {
    let t = Tmp::new("hung");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let s = script();
    script_documents(&mut core, vec![s.clone()]);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert!(core.ara_capture_for_save().is_empty());
    let held = archive_of(&core, &plugin);
    let stores = s.borrow().stores;

    s.borrow_mut().hung = Some("endEditing".into());
    s.borrow_mut().archive = b"newer".to_vec();
    core.frame();
    assert_eq!(
        core.ara_not_responding(&plugin).as_deref(),
        Some("endEditing")
    );
    assert_eq!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Ready),
        "never stopped"
    );
    // The frames keep running (no frame waits for the plugin).
    let started = Instant::now();
    for _ in 0..20 {
        core.frame();
    }
    assert!(started.elapsed() < BOUND);

    // A save asks nothing of it, keeps the last archive and says so.
    core.plugins_capture_for_save();
    assert_eq!(s.borrow().stores, stores, "no request went out");
    assert_eq!(archive_of(&core, &plugin), held);
    let notice = core.last_rejection().expect("the save says so").to_string();
    assert!(
        notice.contains("did not hand over") && notice.contains("last captured"),
        "{notice}"
    );

    // It answers again by itself.
    s.borrow_mut().hung = None;
    core.frame();
    assert_eq!(core.ara_not_responding(&plugin), None);
    assert!(core.ara_capture_for_save().is_empty());
    assert_ne!(
        archive_of(&core, &plugin),
        held,
        "the newer archive is stored now"
    );
}

// ------------------------------------------------------------------ relink and the rate

#[test]
fn relinking_the_source_tells_the_plugin_its_audio_changed_and_marks_the_render_out_of_date() {
    let t = Tmp::new("relink");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    save_render(&mut core, clips[0], 0.5, 0);
    let edit = edit_of(&core, clips[0]);
    let old = core.doc().ara.edits[&edit].asset.clone();
    let before = core.ara_stats(&plugin).unwrap();

    // Other audio of the same length takes the file's place.
    let other: Vec<Vec<f32>> = (0..2)
        .map(|c| {
            (0..20_000)
                .map(|i| ((i * 3 + c) % 500) as f32 / 500.0 - 0.5)
                .collect()
        })
        .collect();
    let mut bundle = core.import_bundle().unwrap();
    let info = bundle
        .add_recording(&AudioData::new(RATE, other).unwrap(), "other")
        .unwrap();
    core.apply_command(Command::RegisterAsset {
        hash: info.hash.clone(),
        meta: atomik_model::AssetMeta {
            channels: info.channels,
            sample_rate: info.sample_rate,
            frames: info.frames,
            original_name: info.original_name.clone(),
        },
    })
    .unwrap();
    core.apply_command(Command::RelinkAsset {
        from: old.clone(),
        to: info.hash.clone(),
    })
    .unwrap();

    assert_eq!(
        core.doc().ara.edits[&edit].asset,
        info.hash,
        "the edit follows the file"
    );
    assert!(core.doc().ara.edits[&edit].generation > 0);
    assert!(
        core.doc().ara.edits[&edit].render_out_of_date(),
        "the render is out of date"
    );
    let graph = core.ara_graph(&plugin).unwrap();
    let source = graph.sources.values().next().expect("the source");
    assert_eq!(
        source.path.file_stem().unwrap().to_string_lossy(),
        info.hash,
        "the plugin reads the new file"
    );
    let after = core.ara_stats(&plugin).unwrap();
    assert_eq!(
        after.source_updates,
        before.source_updates + 1,
        "told its audio changed"
    );
    assert_eq!(
        after.access_changes,
        before.access_changes + 2,
        "access went off for the change and on after it"
    );
    assert_eq!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Ready)
    );
}

#[test]
fn a_sample_rate_conversion_starts_the_session_again_at_the_new_rate_from_its_archive() {
    let t = Tmp::new("rate");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let edit = edit_of(&core, clips[0]);
    let old = core.doc().ara.edits[&edit].asset.clone();
    assert_eq!(core.ara_stats(&plugin).unwrap().starts, 1);

    let mut bundle = core.import_bundle().unwrap();
    let info = bundle.convert_rate(&old, 44_100, "a").unwrap();
    core.apply_command(Command::RegisterAsset {
        hash: info.hash.clone(),
        meta: atomik_model::AssetMeta {
            channels: info.channels,
            sample_rate: info.sample_rate,
            frames: info.frames,
            original_name: info.original_name.clone(),
        },
    })
    .unwrap();
    core.apply_command(Command::ConvertSampleRate {
        rate: 44_100,
        assets: vec![(old, info.hash.clone())],
    })
    .unwrap();
    ready(&mut core, &plugin);
    until(&mut core, "the session to start again", |c| {
        c.ara_stats(&plugin).unwrap().starts == 2
            && c.ara_session_state(&plugin) == Some(AraSessionState::Ready)
    });
    let stats = core.ara_stats(&plugin).unwrap();
    assert_eq!(
        stats.restores, 1,
        "the archive it handed over restores into the new document"
    );
    let graph = core.ara_graph(&plugin).unwrap();
    let source = graph.sources.values().next().expect("the source");
    assert_eq!(source.rate, 44_100);
    assert_eq!(source.frames, info.frames);
    assert_eq!(
        source.path.file_stem().unwrap().to_string_lossy(),
        info.hash,
        "the converted file"
    );
}

// ------------------------------------------------------------------ recovery

#[test]
fn a_snapshot_taken_after_an_edit_in_the_plugin_opens_with_the_render_out_of_date() {
    let t = Tmp::new("recovery");
    let recovery = t.path("recovery");
    std::fs::create_dir_all(&recovery).unwrap();
    let mut core = AppCore::with_doc(OfflineSink::new(), empty_doc(), None);
    let mut c = config(true, &[PKG_ARA]);
    c.paths.recovery = Some(recovery.clone());
    core.configure_plugins(c);
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    save_render(&mut core, clips[0], 0.5, 0);
    let edit = edit_of(&core, clips[0]);

    // The plugin edits; the project has not been saved since.
    let mut editor = Editor::open(&mut core, &plugin);
    editor.edit(&mut core, (100, 5_000), 500, false);
    wait_touched(&mut core, edit);
    editor.close(&mut core);
    core.request_recovery_snapshot();
    tick(&mut core, 1.0);
    core.wait_recovery_writes();
    let snapshot = atomik_plugin_host::RecoveryDir::new(&recovery)
        .newest()
        .expect("a recovery snapshot was written");

    let mut reopened = ara_core();
    reopened.open_recovery(&snapshot).unwrap();
    reopened.wait_background();
    let edits = reopened.ara_edits_of(&plugin);
    assert_eq!(edits.len(), 1);
    assert!(
        edits[0].1.generation > 0,
        "the snapshot carries the generation"
    );
    assert!(
        edits[0].1.render_out_of_date(),
        "the saved render is older than the plugin's edit, so it renders again when it opens"
    );
}

// ------------------------------------------------------------------ responsiveness

/// Makes the test plugin's analysis slow for as long as it lives.
struct SlowAnalysis;

impl SlowAnalysis {
    fn set(ms: u32) -> Self {
        atomik_plugin_vst3::call_test_hook(
            &plugin_file(PKG_ARA),
            "atomik_ara_set_analysis_delay_ms",
            ms,
        )
        .expect("the test plugin exports its analysis hook");
        Self
    }
}

impl Drop for SlowAnalysis {
    fn drop(&mut self) {
        let _ = atomik_plugin_vst3::call_test_hook(
            &plugin_file(PKG_ARA),
            "atomik_ara_set_analysis_delay_ms",
            0,
        );
    }
}

#[test]
fn a_slow_analysis_does_not_hold_the_frames_or_a_save_up() {
    let t = Tmp::new("slow");
    let _slow = SlowAnalysis::set(40);
    let mut core = ara_core();
    // Ten seconds of audio: the test plugin reads it in 4 096-frame chunks and sleeps between them.
    let path = stereo(&t, "long.wav", 480_000);
    core.import_audio(vec![path], ImportTarget::NewTracks, 0);
    core.wait_background();
    let clips: Vec<ClipId> = core
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter().map(|c| c.id)))
        .collect();
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    until(&mut core, "the analysis to start", |c| {
        !c.ara_analysis(&plugin).is_empty()
    });

    // Frames while it runs stay far under the UI's own stall bound.
    let (mut longest, mut frames) = (Duration::ZERO, 0);
    while !core.ara_analysis(&plugin).is_empty() && frames < 30 {
        let started = Instant::now();
        core.frame();
        longest = longest.max(started.elapsed());
        frames += 1;
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(frames >= 10, "the analysis ran for {frames} frames");
    assert!(
        longest < crate::ui_stall::FRAME_STALL * 5,
        "the longest frame took {longest:?}"
    );

    // A save does not wait for it: the analysis is still going when the save is done.
    let file = t.path("song.atomik");
    save_as(&mut core, &file);
    assert!(
        !core.ara_analysis(&plugin).is_empty(),
        "the analysis was still running when the save finished"
    );
    assert!(core.doc().ara.session(&plugin).unwrap().archive.is_some());
}

#[path = "app_core_ara_commands_tests.rs"]
mod commands_tests;
#[path = "app_core_ara_editor_tests.rs"]
mod editor_tests;
#[path = "app_core_ara_jobs_tests.rs"]
mod jobs;

/// Unpacks the archive `file` into the new folder `into` and returns the folder.
fn unpacked(file: &Path, into: &Path) -> PathBuf {
    let done = atomik_audio_file::extract_archive(
        file,
        into,
        &atomik_audio_file::ArchiveLimits::default(),
        &std::sync::atomic::AtomicBool::new(false),
        &AtomicU64::new(0),
    )
    .expect("the archive unpacks");
    done.root
}

#[test]
fn an_export_a_share_and_a_template_carry_the_plugin_archive_and_the_render() {
    let t = Tmp::new("carry");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    let render = save_render(&mut core, clips[0], 0.5, 0);
    save_as(&mut core, &t.path("song.atomik"));
    let blob = archive_of(&core, &plugin).hash;
    let blob_file = format!("{blob}.ara");
    std::fs::create_dir_all(t.path("out")).unwrap();

    // Export Project Archive.
    let archive = t.path("out").join("export.atomikz");
    core.start_archive_export(archive.clone()).unwrap();
    core.wait_background();
    assert!(
        core.last_rejection().is_none_or(|m| !m.contains("failed")),
        "{:?}",
        core.last_rejection()
    );
    let root = unpacked(&archive, &t.path("out").join("exported"));
    assert!(root.join("Ara").join(&blob_file).is_file(), "the archive");
    assert!(
        root.join("Audio").join(format!("{render}.wav")).is_file(),
        "the render"
    );

    // Share.
    let shared = t.path("out").join("share.atomikz");
    let values = atomik_ui::ShareValues {
        preview: false,
        stems: false,
        ..atomik_ui::ShareValues::default()
    };
    core.start_share(shared.clone(), &values).unwrap();
    core.wait_background();
    let root = unpacked(&shared, &t.path("out").join("shared"));
    assert!(root.join("Ara").join(&blob_file).is_file(), "the archive");
    assert!(root.join("Audio").join(format!("{render}.wav")).is_file());

    // Save as Template: the archive the song uses goes, others do not.
    core.set_library_root(Some(t.path("lib").join("Library")));
    let stray = core
        .import_bundle()
        .unwrap()
        .write_blob(b"not used")
        .unwrap();
    let template = core.save_as_template("Edited").unwrap();
    let folder = template.parent().unwrap();
    assert!(folder.join("Ara").join(&blob_file).is_file());
    assert!(
        !folder.join("Ara").join(format!("{stray}.ara")).exists(),
        "an archive nothing uses stays behind"
    );
    assert!(folder.join("Audio").join(format!("{render}.wav")).is_file());
}

#[test]
fn the_combined_save_notice_is_translated_whole() {
    use atomik_ui::i18n::{Lang, translate, with_language};
    let renders = [
        ara_core::ara_unfinished_notice(&["a.wav".to_owned()]),
        ara_core::ara_unfinished_notice(&["a.wav".to_owned(), "b.wav".to_owned()]),
    ];
    let archives = [
        ara_core::ara_not_handed_notice(&["Some Plugin".to_owned()], true),
        ara_core::ara_not_handed_notice(&["Some Plugin".to_owned()], false),
        ara_core::ara_not_handed_notice(
            &["Some Plugin".to_owned(), "Other Plugin".to_owned()],
            true,
        ),
    ];
    assert_eq!(ara_core::join_save_notices(None, None), None);
    for r in &renders {
        for a in &archives {
            let both = ara_core::join_save_notices(Some(r.clone()), Some(a.clone())).unwrap();
            let french = with_language(Lang::French, || translate(&both)).expect("an entry fits");
            let (fr_r, fr_a) = with_language(Lang::French, || {
                (translate(r).unwrap(), translate(a).unwrap())
            });
            assert_eq!(french, format!("{fr_r} {fr_a}"), "{both}");
        }
    }
}

#[test]
fn a_crashed_session_reloads_by_itself_once_and_a_second_crash_waits_for_reload() {
    let t = Tmp::new("auto");
    let mut core = ara_core();
    let clips = song(&mut core, &t, &["a.wav"]);
    let plugin = ara_plugin(&core);
    let (first, second, third) = (script(), script(), script());
    script_documents(
        &mut core,
        vec![first.clone(), second.clone(), third.clone()],
    );
    attach(&mut core, &clips, &plugin);
    ready(&mut core, &plugin);
    assert!(core.ara_capture_for_save().is_empty());

    // The first crash: CRASHED shows, nothing reloads at once, and a few seconds on it does.
    first.borrow_mut().lost = Some("exit code 3".into());
    core.frame();
    assert!(matches!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Crashed(_))
    ));
    assert!(
        core.last_rejection()
            .is_some_and(|m| m.contains("by itself")),
        "{:?}",
        core.last_rejection()
    );
    tick(&mut core, 0.5);
    assert!(matches!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Crashed(_))
    ));
    tick(&mut core, 3.0);
    ready(&mut core, &plugin);
    assert_eq!(
        second.borrow().restores,
        vec![b"archive one".to_vec()],
        "the new process restores the last captured archive"
    );

    // A crash soon after stays CRASHED, however long it waits.
    second.borrow_mut().lost = Some("exit code 4".into());
    core.frame();
    assert!(
        core.last_rejection().is_some_and(|m| m.contains("again")),
        "{:?}",
        core.last_rejection()
    );
    for _ in 0..4 {
        tick(&mut core, 10.0);
    }
    assert!(matches!(
        core.ara_session_state(&plugin),
        Some(AraSessionState::Crashed(_))
    ));
    assert!(third.borrow().restores.is_empty());

    // RELOAD works, and gives the allowance back.
    assert!(core.ara_reload(&plugin));
    ready(&mut core, &plugin);
    assert_eq!(third.borrow().restores.len(), 1);
    third.borrow_mut().lost = Some("exit code 5".into());
    core.frame();
    assert!(
        core.last_rejection()
            .is_some_and(|m| m.contains("by itself")),
        "{:?}",
        core.last_rejection()
    );
}
