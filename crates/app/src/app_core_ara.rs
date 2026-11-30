//! ARA sessions in the app core: one session per ARA plugin of the song.
//!
//! A session ties the song's ARA edits (`atomik_model::ara`) to the plugin's own document: the
//! plugin is told the song's tracks, audio files and clips (the graph, see
//! `app_core_ara_graph.rs`), keeps its edit of every audio clip, and its archive is saved in the
//! project. The sound never depends on
//! the session: the clips play their saved renders, so a project plays, bounces and saves the
//! same with the plugin running, crashed, missing or not responding. This module is the
//! session's life; the renders themselves are made by a later stage.
//!
//! # The state machine
//!
//! ```text
//! (a document session) ──► Starting ──► Restoring ──► Ready
//!                              │             │          │
//!                              ▼             ▼          ▼
//!                           Missing       Failed     Crashed
//! ```
//!
//! * **Starting.** The plugin is resolved against the catalogue: the same plugin, else an
//!   installed ARA plugin whose archive id (or one it lists as readable) is the saved one. None
//!   makes the session **Missing**: nothing is sent, the project plays its renders, the archive
//!   stays in the project byte for byte, and the session starts by itself when a rescan finds
//!   the plugin (no restart). With the sandbox on, the plugin opens in a child process of its
//!   own, one per song and plugin; with it off the document lives in this process. Either way
//!   it is an [`AraDocument`], polled each frame, never waited for.
//! * **Restoring.** The graph is made and the saved archive restored in one edit cycle. A
//!   project with no archive yet goes straight to Ready.
//! * **Ready.** Only now the document's graph follows the song: after every command, undo, redo
//!   and load the graph is built again (`graph::build`), compared with the one the plugin
//!   holds and the difference sent as one edit cycle (`atomik_plugin_ara::plan`). The other
//!   states keep the last graph unsent, so a RELOAD sends everything again.
//! * **Failed(reason).** The plugin refused to start or to restore, or failed an edit cycle: its
//!   words are the reason, the archive is kept and nothing is captured over it until RELOAD.
//!   A crash while starting or restoring is Failed too.
//! * **Crashed(reason).** The plugin's process ended while the session was Ready: noticed by
//!   the next poll. The clips go on playing their renders; RELOAD starts a new process and
//!   restores the last captured archive (what the plugin held since is lost, and the notice
//!   says so). A few seconds after the crash the session does that by itself, once: a crash
//!   within five minutes of that reload stays crashed until RELOAD (which gives the allowance
//!   back).
//!
//! A plugin that is alive but silent is **not responding**, not stopped: calls queue, a save
//! keeps the last archive and says so, and the state clears by itself when it answers again.
//!
//! # Archive capture
//!
//! Like a plugin's state (`request_capture_for` in `app_core_plugins.rs`): one request is out at
//! most; the
//! plugin reports that its data changed and, one quiet second later, the archive is asked for;
//! changes that come while the request is out ask again when it lands (`again`); an answer from
//! before a restart or a restore is dropped (`stale`). The archive is stored as a file of the
//! project's `Ara/` folder named by its content ([`atomik_audio_file::Bundle::write_blob`]) and
//! recorded with [`AraCommand::SyncArchive`] when it differs from the one the project holds, so
//! a second save without changes writes no file. A save captures synchronously, bounded, and
//! names the plugin when it did not answer in time.
//!
//! # The undo history
//!
//! An edit that a detach or a deleted clip took out of the document is still in the undo
//! history ([`atomik_model::Document::ara_edits_in_history`]): its modification stays in the
//! plugin, deactivated, with what it held, and an undo makes it active again. Once the history
//! lets go of it the plugin destroys it. This is how a frozen render's asset is kept alive by
//! the history's asset walk. A clip on the clipboard needs nothing more: a paste into the song
//! whose edit is gone is a plain clip on the sound it played (the model's rule), so there is no
//! edit left to keep.
//!
//! # Changes that reach the plugin
//!
//! A relinked or converted source is told to the plugin with its sample access switched off
//! around the change, so it reads the new audio; a change of the project's sample rate, or of
//! the folder the audio lives in for a plugin in its own process, starts the session again
//! from a freshly captured archive. What the plugin reports (its modification changed) raises
//! the edit's generation ([`AraCommand::Touch`]), which marks its saved render out of date.
//!
//! # Renders
//!
//! The plugin's reports also feed the render scheduler: the jobs it plans run on a render
//! instance of the session (`app_core_ara_jobs.rs`), their patches go to the render store
//! (`app_core_ara_render.rs`), and the store is written into the project by the flush
//! (`app_core_ara_flush.rs`).

use super::AppCore;
use crate::sink::EngineSink;
use atomik_audio_file::WavStreamReader;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_model::ara::{AraBlob, AraEdit, AraEditId};
use atomik_model::{AraCommand, ClipId, Command};
use atomik_plugin_ara::{
    AnalysisState, AraAnswer, AraDocument, AraError, AraEvent, CallId, GraphOp, GraphSpec,
    LocalAraDocument, SourceId, SourceOpener, SourceRead, SourceSpec, plan,
};
use atomik_plugin_host::{AraDocumentId, AraInfo, PluginBackend};
use atomik_plugin_sandbox::{AraOpenConfig, PendingAraDocument};
use atomik_ui::arrangement::{AraClipState, AraMark};
pub use editor::{AraEditorState, AraEditorTarget};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[path = "app_core_ara_commands.rs"]
mod commands;
#[path = "app_core_ara_editor.rs"]
mod editor;
#[path = "app_core_ara_flush.rs"]
mod flush;
#[cfg(test)]
pub(crate) use flush::ara_unfinished_notice;
#[path = "app_core_ara_graph.rs"]
mod graph;
#[path = "app_core_ara_jobs.rs"]
mod jobs;
#[path = "app_core_ara_waves.rs"]
mod waves;

/// How long the plugin is quiet after a change before the archive is asked for.
pub const ARA_QUIET_SECS: f64 = 1.0;
/// The most a save waits for a plugin's archive, wall clock.
const SAVE_WAIT: Duration = Duration::from_secs(10);
/// The most steps one session takes in one frame (a document in this process answers every call
/// at once, so a frame can run several).
const MAX_STEPS: usize = 64;
/// The content update flag that says the signal did not change: the plugin's report is not a
/// change of sound. A copy of the interface's value, which this crate does not depend on.
const SIGNAL_UNCHANGED: i32 = 1;

/// How long a crashed session waits before it reloads by itself, in seconds of the frame clock.
const AUTO_RELOAD_DELAY_SECS: f64 = 3.0;
/// A crash this soon after a reload by itself stays crashed until RELOAD.
const CRASH_RELOAD_WINDOW_SECS: f64 = 300.0;

/// Where an ARA session is (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AraSessionState {
    /// The plugin is starting.
    Starting,
    /// The plugin restores its saved archive.
    Restoring,
    /// The plugin follows the song.
    Ready,
    /// The plugin could not start, restore or follow the song; the plugin's words.
    Failed(String),
    /// The plugin's process ended; the reason.
    Crashed(String),
    /// The plugin is not installed, disabled, quarantined or plugins are off.
    Missing,
}

impl AraSessionState {
    /// The word a clip's chip shows.
    pub fn label(&self) -> &'static str {
        match self {
            AraSessionState::Starting => "STARTING",
            AraSessionState::Restoring => "RESTORING",
            AraSessionState::Ready => "READY",
            AraSessionState::Failed(_) => "FAILED",
            AraSessionState::Crashed(_) => "CRASHED",
            AraSessionState::Missing => "MISSING",
        }
    }
}

/// What a session did, counted (for tests and the plugin log).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AraStats {
    /// Plugin processes or documents started.
    pub starts: u64,
    /// Edit cycles that were answered.
    pub cycles: u64,
    /// Restores that were answered.
    pub restores: u64,
    /// Archives asked for.
    pub stores: u64,
    /// Archives that differed from the project's and were written.
    pub archives: u64,
    /// Switches of sample access.
    pub access_changes: u64,
    /// Sources the plugin was told changed.
    pub source_updates: u64,
    /// Render jobs started.
    pub renders: u64,
    /// The source frames `(first, end)` of the last render job started.
    pub last_render: Option<(u64, u64)>,
    /// Times the editor's monitor thread was started.
    pub monitors: u64,
    /// Times the editor renderer was told its sequences.
    pub scopes: u64,
    /// Times the editor view was told the selection.
    pub selections: u64,
    /// Times the preview voice was handed to the editor's sound.
    pub voices: u64,
}

/// The call a session has out.
enum Call {
    Apply,
    Access(SourceId, bool),
    Restore,
    Store(Store),
}

/// What an archive request is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Store {
    /// The restart count the request was made in: a later answer is stale.
    epoch: u64,
    /// What follows when it lands.
    then: AfterStore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AfterStore {
    Nothing,
    /// The session starts again from the archive that landed.
    Restart,
}

/// One session.
struct Session {
    state: AraSessionState,
    /// The installed plugin that stands in for the song's plugin.
    resolved: Option<PluginRef>,
    doc: Option<Box<dyn AraDocument>>,
    opening: Option<PendingAraDocument>,
    /// The project rate the document was opened at.
    rate: u32,
    /// The folders a plugin in its own process may read audio from (empty in this process).
    folders: Vec<PathBuf>,
    /// The graph to send: the song's, kept while the session is not Ready.
    desired: Option<GraphSpec>,
    /// The audio file (its name) the plugin was last told each source is.
    told: BTreeMap<SourceId, String>,
    /// The sources whose sample access is on.
    access: BTreeSet<SourceId>,
    /// Sources whose access the plugin refused to change: not asked again.
    refused: BTreeSet<SourceId>,
    call: Option<(CallId, Call)>,
    /// Counts restarts: an archive that was asked for before one is stale.
    epoch: u64,
    /// When the plugin last reported a change nobody has captured.
    dirty_since: Option<f64>,
    /// A save waits for an archive now.
    force_store: bool,
    /// How a forced store ended: true when the archive is the plugin's current one.
    forced: Option<bool>,
    /// Why the plugin is not responding, while it is.
    not_responding: Option<String>,
    /// The analysis of each source: 0 to 1.
    progress: BTreeMap<SourceId, f32>,
    /// The session starts again once the archive is in.
    restart: bool,
    /// When a crashed session reloads by itself (the frame clock), if it is going to.
    auto_due: Option<f64>,
    /// When the session last reloaded by itself after a crash.
    auto_reload: Option<f64>,
    stats: AraStats,
    /// The render jobs of the session (see `app_core_ara_jobs.rs`).
    jobs: jobs::Jobs,
    /// The plugin's editor (see `app_core_ara_editor.rs`).
    editor: editor::Editor,
}

impl Session {
    fn new(resolved: Option<PluginRef>) -> Self {
        Self {
            state: AraSessionState::Starting,
            resolved,
            doc: None,
            opening: None,
            rate: 0,
            folders: Vec::new(),
            desired: None,
            told: BTreeMap::new(),
            access: BTreeSet::new(),
            refused: BTreeSet::new(),
            call: None,
            epoch: 0,
            dirty_since: None,
            force_store: false,
            forced: None,
            not_responding: None,
            progress: BTreeMap::new(),
            restart: false,
            auto_due: None,
            auto_reload: None,
            stats: AraStats::default(),
            jobs: jobs::Jobs::default(),
            editor: editor::Editor::default(),
        }
    }

    /// Forgets everything of the plugin's side, keeping the graph to send.
    fn forget_plugin(&mut self) {
        self.doc = None;
        self.opening = None;
        self.told.clear();
        self.access.clear();
        self.refused.clear();
        self.call = None;
        self.epoch += 1;
        self.dirty_since = None;
        self.force_store = false;
        self.not_responding = None;
        self.progress.clear();
        self.restart = false;
        self.jobs.forget();
        self.editor = editor::Editor::default();
    }
}

/// The sessions of the app core.
#[derive(Default)]
pub(super) struct AraSessions {
    sessions: BTreeMap<PluginRef, Session>,
    /// The document revision the graphs were last built at.
    synced: Option<u64>,
    /// The frame clock.
    clock: f64,
    /// The edits a MakeUnique made: each is a copy of the edit it names.
    clones: BTreeMap<AraEditId, AraEditId>,
    /// What the edits sound like now (see `app_core_ara_render.rs`).
    pub(super) store: super::ara_render::RenderStore,
    /// The edits each session is calculating (a job running, or waiting for the quiet time).
    pub(super) calc: BTreeMap<PluginRef, BTreeSet<AraEditId>>,
    /// A save is waiting for the renders: jobs start without the quiet wait.
    pub(super) flushing: bool,
    /// The wait of a save of the window (see `app_core_ara_flush.rs`).
    wait: Option<flush::SaveWait>,
    /// The sessions are being stepped by `ara_drive_all`.
    driving: bool,
    /// The wait of the save that is starting is over: the flush does not wait again.
    pub(super) waited: bool,
    /// Set by whoever ends the save's wait for renders.
    pub(super) skip: Arc<std::sync::atomic::AtomicBool>,
    /// Edits whose buffers the store could not keep in memory: written at the next frame.
    pub(super) early: BTreeSet<AraEditId>,
    /// The windows of the editors, by the key their window state is kept under: the plugin and
    /// the editor instance.
    pub(super) editor_keys:
        BTreeMap<atomik_model::DeviceKey, (PluginRef, atomik_plugin_host::InstanceId)>,
    /// The arrangement shows ARA marks (so a song without ARA clips clears them once).
    pub(super) marked: bool,
    /// The peaks the views were given for each edit's buffer (see `app_core_ara_waves.rs`).
    shown: BTreeMap<AraEditId, waves::Shown>,
    /// The peak builds running on workers, one per edit.
    building: BTreeMap<AraEditId, waves::Building>,
    /// The frame count of the app (the editor's selection is sent at most once in a frame).
    pub(super) frame: u64,
    /// The plugins' requests for the transport, to be carried out when the sessions are back.
    pub(super) requests: Vec<atomik_plugin_ara::PlaybackRequest>,
    /// Requests that moved the transport, and requests the setting turned away.
    pub(super) transport_moves: u64,
    pub(super) transport_refused: u64,
    /// Opens the document of a plugin in a test.
    #[cfg(test)]
    pub(super) open_with: Option<TestOpen>,
}

impl AraSessions {
    /// The instance of the editor whose window state is kept under `key`.
    pub(super) fn editor_instance_of(
        &self,
        key: &atomik_model::DeviceKey,
    ) -> Option<atomik_plugin_host::InstanceId> {
        self.editor_keys.get(key).map(|(_, id)| *id)
    }

    /// The key the window state of the editor instance `id` is kept under.
    pub(super) fn editor_key_of(
        &self,
        id: atomik_plugin_host::InstanceId,
    ) -> Option<atomik_model::DeviceKey> {
        self.editor_keys
            .iter()
            .find(|(_, (_, i))| *i == id)
            .map(|(k, _)| k.clone())
    }
}

/// What a test gives the app instead of a plugin (`None`: open it for real).
#[cfg(test)]
pub(super) type TestOpen =
    Box<dyn FnMut(&PluginRef) -> Option<Result<Box<dyn AraDocument>, AraError>>>;

/// The notice after a save when the plugin of a session did not hand over its archive in time
/// (`stored`: the project holds an archive of an earlier capture).
pub(crate) fn ara_not_handed_notice(names: &[String], stored: bool) -> String {
    match names {
        [one] if stored => format!(
            "{one} did not hand over its current ARA edits; its last captured edits were saved."
        ),
        [one] => format!(
            "{one} did not hand over its ARA edits and none were captured before; the project was saved without them."
        ),
        many => format!(
            "{} did not hand over their current ARA edits; their last captured edits were saved.",
            many.join(", ")
        ),
    }
}

/// The one notice of a save for the renders that did not finish and the archives that were not
/// handed over: the two sentences, one after the other. The French catalogue holds an entry for
/// each pair, so the whole text is translated (see `crates/ui/locales/fr.txt`).
pub(crate) fn join_save_notices(
    renders: Option<String>,
    archives: Option<String>,
) -> Option<String> {
    match (renders, archives) {
        (Some(r), Some(a)) => Some(format!("{r} {a}")),
        (r, a) => r.or(a),
    }
}

/// The app log line of a session that changed state.
fn state_line(plugin: &str, state: &AraSessionState) -> String {
    match state {
        AraSessionState::Failed(why) => format!("ARA [{plugin}] failed: {why}"),
        AraSessionState::Crashed(why) => format!("ARA [{plugin}] process ended: {why}"),
        other => format!("ARA [{plugin}] {}", other.label().to_lowercase()),
    }
}

/// The reader of an audio file for a plugin in this process.
struct WavRead {
    reader: WavStreamReader,
    scratch: Vec<Vec<f32>>,
}

impl SourceRead for WavRead {
    fn read(&mut self, position: u64, out: &mut [&mut [f32]]) -> io::Result<()> {
        let want = out.first().map_or(0, |c| c.len());
        for c in &mut self.scratch {
            c.resize(want, 0.0);
        }
        self.reader
            .read_frames(position, &mut self.scratch)
            .map_err(|e| io::Error::other(e.to_string()))?;
        for (to, from) in out.iter_mut().zip(&self.scratch) {
            to.copy_from_slice(from);
        }
        Ok(())
    }
}

/// Opens the audio files of the project's bundle for a plugin in this process. The paths come
/// from the app's own graph, so nothing outside the bundle is asked for.
struct FileOpener;

impl SourceOpener for FileOpener {
    fn open(&self, source: &SourceSpec) -> io::Result<Box<dyn SourceRead>> {
        let reader =
            WavStreamReader::open(&source.path).map_err(|e| io::Error::other(e.to_string()))?;
        if reader.channel_count() != usize::from(source.channels) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the file does not have the source's channels",
            ));
        }
        let scratch = vec![Vec::new(); reader.channel_count()];
        Ok(Box::new(WavRead { reader, scratch }))
    }
}

/// The name of the audio file behind a source's path: the asset's hash.
fn file_name(source: &SourceSpec) -> String {
    source
        .path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl<S: EngineSink> AppCore<S> {
    // ------------------------------------------------------------------ questions

    /// Where the session of `plugin` is, if the song has one.
    pub fn ara_session_state(&self, plugin: &PluginRef) -> Option<AraSessionState> {
        self.ara.sessions.get(plugin).map(|s| s.state.clone())
    }

    /// Every session and where it is.
    pub fn ara_sessions(&self) -> Vec<(PluginRef, AraSessionState)> {
        self.ara
            .sessions
            .iter()
            .map(|(p, s)| (p.clone(), s.state.clone()))
            .collect()
    }

    /// Why the plugin of a session is not responding, while it is: it is alive but did not
    /// answer a call.
    pub fn ara_not_responding(&self, plugin: &PluginRef) -> Option<String> {
        self.ara
            .sessions
            .get(plugin)
            .and_then(|s| s.not_responding.clone())
    }

    /// How far the plugin's analysis of each source is, `(source number, 0 to 1)`.
    pub fn ara_analysis(&self, plugin: &PluginRef) -> Vec<(u64, f32)> {
        self.ara
            .sessions
            .get(plugin)
            .map(|s| s.progress.iter().map(|(id, p)| (id.0, *p)).collect())
            .unwrap_or_default()
    }

    /// What a session did so far.
    #[doc(hidden)]
    pub fn ara_stats(&self, plugin: &PluginRef) -> Option<AraStats> {
        self.ara.sessions.get(plugin).map(|s| s.stats)
    }

    /// The graph the plugin holds (tests).
    #[doc(hidden)]
    pub fn ara_graph(&self, plugin: &PluginRef) -> Option<&GraphSpec> {
        self.ara
            .sessions
            .get(plugin)
            .and_then(|s| s.doc.as_ref())
            .map(|d| d.graph())
    }

    /// The id instances are bound to the plugin's document by (tests and the stage that makes
    /// the instances).
    #[doc(hidden)]
    pub fn ara_document_id(&self, plugin: &PluginRef) -> Option<AraDocumentId> {
        self.ara
            .sessions
            .get(plugin)
            .and_then(|s| s.doc.as_ref())
            .map(|d| d.id())
    }

    /// The plugin that stands in for the song's `plugin` (tests).
    #[doc(hidden)]
    pub fn ara_resolved(&self, plugin: &PluginRef) -> Option<PluginRef> {
        self.ara
            .sessions
            .get(plugin)
            .and_then(|s| s.resolved.clone())
    }

    // ------------------------------------------------------------------ catalogue

    /// The installed ARA plugin that stands in for `plugin`, whose edits were saved with
    /// `info`: the plugin itself when it is usable, else the first usable one whose archive id,
    /// or one it lists as readable, is the saved one.
    fn ara_resolve(
        &self,
        plugin: &PluginRef,
        info: &atomik_model::ara::AraSessionInfo,
    ) -> Option<PluginRef> {
        let p = &self.plugins;
        let usable = |e: &atomik_plugin_host::PluginEntry| {
            p.settings.enabled
                && e.status == atomik_plugin_host::PluginStatus::Ok
                && e.plugin.format == PluginFormat::Vst3
                && e.ara.is_some()
                && !p.user.is_quarantined(&e.plugin.type_id())
        };
        let catalog = p.host.catalog();
        if let Some(e) = catalog.entry(plugin)
            && usable(e)
        {
            return Some(e.plugin.clone());
        }
        if info.archive_id.is_empty() {
            return None;
        }
        catalog
            .entries()
            .iter()
            .filter(|e| usable(e))
            .find(|e| {
                e.ara.as_deref().is_some_and(|a: &AraInfo| {
                    a.archive_id == info.archive_id
                        || a.compatible_archive_ids.contains(&info.archive_id)
                })
            })
            .map(|e| e.plugin.clone())
    }

    /// The catalogue changed (a rescan, a plugin enabled or disabled, plugins turned on or off):
    /// sessions whose plugin came back start, and sessions whose plugin went away become
    /// missing (their last archive is asked for first, as far as the plugin answers).
    pub(super) fn ara_catalog_changed(&mut self) {
        let plugins: Vec<PluginRef> = self.ara.sessions.keys().cloned().collect();
        for plugin in plugins {
            let Some(mut s) = self.ara.sessions.remove(&plugin) else {
                continue;
            };
            let info = self
                .doc()
                .ara
                .session(&plugin)
                .map(|x| x.info.clone())
                .unwrap_or_default();
            let resolved = self.ara_resolve(&plugin, &info);
            if resolved != s.resolved {
                if s.doc.is_some() && s.state == AraSessionState::Ready {
                    // Last archive, as far as the plugin answers, before it goes.
                    let _ = self.ara_store_now(&plugin, &mut s);
                }
                let before = s.state.clone();
                self.ara_release_render(&mut s);
                s.forget_plugin();
                s.resolved = resolved;
                s.state = if s.resolved.is_some() {
                    AraSessionState::Starting
                } else {
                    AraSessionState::Missing
                };
                if s.state != before {
                    self.ara_log(&plugin, &s.state);
                }
            }
            self.ara.sessions.insert(plugin, s);
        }
        self.ara_drive_all();
    }

    fn ara_log(&mut self, plugin: &PluginRef, state: &AraSessionState) {
        let name = self
            .plugins
            .host
            .catalog()
            .entry(plugin)
            .map_or_else(|| plugin.id.clone(), |e| e.name.clone());
        let line = state_line(&name, state);
        self.plugins.log(line);
    }

    // ------------------------------------------------------------------ sync with the document

    /// Builds the graph of every session from the document and drives the sessions: called after
    /// every command, undo, redo and load, and by the frame when the document changed.
    pub(super) fn ara_sync(&mut self) {
        let revision = self.document.revision();
        self.ara.synced = Some(revision);
        let doc_plugins: BTreeSet<PluginRef> = self
            .doc()
            .ara
            .sessions
            .iter()
            .map(|s| s.plugin.clone())
            .collect();
        if doc_plugins.is_empty() && self.ara.sessions.is_empty() {
            return;
        }
        let held = self.document.ara_edits_in_history();
        let mut wanted = doc_plugins.clone();
        wanted.extend(held.values().map(|e| e.plugin.clone()));
        for plugin in &doc_plugins {
            if self.ara.sessions.contains_key(plugin) {
                continue;
            }
            let info = self
                .doc()
                .ara
                .session(plugin)
                .map(|s| s.info.clone())
                .unwrap_or_default();
            let resolved = self.ara_resolve(plugin, &info);
            let mut s = Session::new(resolved);
            if s.resolved.is_none() {
                s.state = AraSessionState::Missing;
                self.ara_log(plugin, &s.state);
            }
            self.ara.sessions.insert(plugin.clone(), s);
        }
        let gone: Vec<PluginRef> = self
            .ara
            .sessions
            .keys()
            .filter(|p| !wanted.contains(*p))
            .cloned()
            .collect();
        for plugin in gone {
            if let Some(s) = self.ara.sessions.remove(&plugin) {
                self.ara.calc.remove(&plugin);
                self.ara_close(s);
            }
        }
        let name = {
            let title = self.doc().info.title.trim();
            if title.is_empty() {
                "Atomik Rack project".to_string()
            } else {
                title.to_string()
            }
        };
        let bundle = self.bundle_clone();
        let path_of = |hash: &str| {
            bundle
                .as_ref()
                .map(|b| b.asset_path(hash))
                .unwrap_or_default()
        };
        let plugins: Vec<PluginRef> = self.ara.sessions.keys().cloned().collect();
        for plugin in plugins {
            let mut built = graph::build(&graph::GraphInput {
                doc: self.doc(),
                plugin: &plugin,
                held: &held,
                name: &name,
                path_of: &path_of,
            });
            // A new edit that a MakeUnique cloned is a clone in the plugin too.
            for (new, from) in &self.ara.clones {
                let new = atomik_plugin_ara::ModificationId(new.0);
                let from = atomik_plugin_ara::ModificationId(from.0);
                if built.modifications.contains_key(&from)
                    && let Some(m) = built.modifications.get_mut(&new)
                {
                    m.clone_of = Some(from);
                }
            }
            if let Some(s) = self.ara.sessions.get_mut(&plugin) {
                s.desired = Some(built);
            }
        }
        self.ara_drive_all();
    }

    /// Notes the edits each clip of a MakeUnique points at, to learn which edit is the copy of
    /// which once the command went through.
    pub(super) fn ara_unique_before(&self, command: &Command) -> Option<Vec<(ClipId, AraEditId)>> {
        let Command::Ara(AraCommand::MakeUnique { clips }) = command else {
            return None;
        };
        Some(
            clips
                .iter()
                .filter_map(|c| {
                    let (_, _, clip) = self.doc().song.clip(*c)?;
                    match &clip.content {
                        atomik_model::ClipContent::Audio(a) => Some((*c, a.ara?)),
                        _ => None,
                    }
                })
                .collect(),
        )
    }

    /// Records the copies a MakeUnique made (see [`Self::ara_unique_before`]).
    pub(super) fn ara_unique_after(&mut self, before: Option<Vec<(ClipId, AraEditId)>>) {
        for (clip, old) in before.into_iter().flatten() {
            let Some((_, _, c)) = self.doc().song.clip(clip) else {
                continue;
            };
            if let atomik_model::ClipContent::Audio(a) = &c.content
                && let Some(new) = a.ara
                && new != old
            {
                self.ara.clones.insert(new, old);
            }
        }
    }

    // ------------------------------------------------------------------ per frame

    /// The per-frame work: sync when the document changed, poll the documents, take answers and
    /// send what is due.
    pub(super) fn ara_frame(&mut self) {
        if self.ara.sessions.is_empty() && self.doc().ara.sessions.is_empty() {
            if self.ara.marked || !self.ara.shown.is_empty() {
                self.show_ara_marks();
            }
            return;
        }
        if self.ara.synced != Some(self.document.revision()) {
            self.ara_sync();
        } else {
            self.ara_drive_all();
        }
        self.ara_write_early();
        self.show_ara_marks();
    }

    /// Tells the arrangement which clips an ARA plugin edits and where each plugin is: the ARA
    /// marker, and the chip of a plugin that is missing, failed, ended or does not answer, or
    /// whose render is out of date (a render being calculated shows CALC instead).
    pub(super) fn show_ara_marks(&mut self) {
        let mut marks = BTreeMap::new();
        let doc = self.doc();
        if !doc.ara.edits.is_empty() {
            let calculating = self.ara_calculating();
            let clips = doc.song.tracks.iter().flat_map(|t| {
                t.lanes
                    .iter()
                    .flat_map(|l| l.clips.iter())
                    .filter_map(|c| match &c.content {
                        atomik_model::ClipContent::Audio(a) => a.ara.map(|e| (c.id, e)),
                        _ => None,
                    })
            });
            for (clip, edit_id) in clips {
                let Some(edit) = doc.ara.edits.get(&edit_id) else {
                    continue;
                };
                let plugin = &edit.plugin;
                let outdated = edit.generation > 0
                    && !calculating.contains(&edit_id)
                    && (edit.render_out_of_date()
                        || self
                            .ara
                            .store
                            .generation(edit_id)
                            .is_some_and(|g| g != edit.generation));
                let state = match self.ara_session_state(plugin) {
                    Some(AraSessionState::Missing) => AraClipState::Missing,
                    Some(AraSessionState::Failed(why)) => AraClipState::Failed(why),
                    Some(AraSessionState::Crashed(why)) => AraClipState::Crashed(why),
                    _ => match self.ara_not_responding(plugin) {
                        Some(why) => AraClipState::NotResponding(why),
                        None if outdated => AraClipState::OutOfDate,
                        None => AraClipState::Ready,
                    },
                };
                marks.insert(
                    clip,
                    AraMark {
                        plugin: self.ara_name(plugin),
                        state,
                    },
                );
            }
        }
        self.ara.marked = !marks.is_empty();
        self.arrangement.set_ara_clips(marks);
        self.show_ara_waves();
    }

    /// Takes the frame clock the quiet period counts on.
    pub(super) fn ara_tick(&mut self, now: f64) {
        self.ara.clock = now;
        self.ara_frame();
    }

    /// Whether the sessions are being stepped (each is out of its place meanwhile).
    pub(crate) fn ara_driving(&self) -> bool {
        self.ara.driving
    }

    fn ara_drive_all(&mut self) {
        self.ara.driving = true;
        self.ara_drive_sessions();
        self.ara.driving = false;
        self.ara_run_requests();
    }

    fn ara_drive_sessions(&mut self) {
        let plugins: Vec<PluginRef> = self.ara.sessions.keys().cloned().collect();
        for plugin in plugins {
            let Some(mut s) = self.ara.sessions.remove(&plugin) else {
                continue;
            };
            self.ara_events(&plugin, &mut s);
            for _ in 0..MAX_STEPS {
                if !self.ara_step(&plugin, &mut s) {
                    break;
                }
            }
            self.ara_jobs(&plugin, &mut s);
            self.ara_editor(&plugin, &mut s);
            self.ara.sessions.insert(plugin, s);
        }
    }

    /// Ends the session of a plugin the song no longer needs: the document is closed.
    fn ara_close(&mut self, mut s: Session) {
        self.ara_release_render(&mut s);
        if let Some(doc) = s.doc.as_mut() {
            let _ = doc.begin_close();
        }
        s.forget_plugin();
    }

    /// Ends every session (a new project, exit).
    pub(super) fn ara_discard(&mut self) {
        self.ara.wait = None;
        self.ara.flushing = false;
        self.ara_wait_banner(None);
        let sessions = std::mem::take(&mut self.ara.sessions);
        for (_, s) in sessions {
            self.ara_close(s);
        }
        self.ara.synced = None;
        self.ara.clones.clear();
        self.ara.store.clear();
        self.ara.calc.clear();
        self.ara.early.clear();
    }

    // ------------------------------------------------------------------ the plugin's reports

    /// Takes what the plugin reported: analysis progress and changes of what it holds.
    fn ara_events(&mut self, plugin: &PluginRef, s: &mut Session) {
        let Some(doc) = s.doc.as_mut() else { return };
        let events = doc.poll();
        let responding = doc.not_responding();
        if responding != s.not_responding {
            let name = plugin.id.clone();
            match &responding {
                Some(call) => self.plugins.log(format!(
                    "ARA [{name}] not responding: the process is alive but did not answer {call}; it is left running"
                )),
                None => self.plugins.log(format!("ARA [{name}] responding again")),
            }
            s.not_responding = responding;
        }
        for event in events {
            match event {
                AraEvent::AnalysisProgress { source, state } => match state {
                    AnalysisState::Started => {
                        s.progress.insert(source, 0.0);
                    }
                    AnalysisState::Updated(p) => {
                        s.progress.insert(source, p.clamp(0.0, 1.0));
                    }
                    AnalysisState::Completed => {
                        s.progress.remove(&source);
                    }
                },
                AraEvent::ModificationChanged {
                    modification,
                    range,
                    flags,
                } => self.ara_changed(plugin, s, vec![AraEditId(modification.0)], flags, range),
                AraEvent::SourceContentChanged {
                    source,
                    range,
                    flags,
                } => {
                    let edits: Vec<AraEditId> = self
                        .doc()
                        .ara
                        .edits
                        .iter()
                        .filter(|(_, e)| &e.plugin == plugin && e.source == source.0)
                        .map(|(id, _)| *id)
                        .collect();
                    self.ara_changed(plugin, s, edits, flags, range);
                }
                AraEvent::RegionChanged { region, flags, .. } => {
                    let edit =
                        self.doc()
                            .song
                            .clip(ClipId(region.0))
                            .and_then(|(_, _, c)| match &c.content {
                                atomik_model::ClipContent::Audio(a) => a.ara,
                                _ => None,
                            });
                    self.ara_changed(plugin, s, edit.into_iter().collect(), flags, None);
                }
                AraEvent::DocumentDataChanged => {
                    s.dirty_since.get_or_insert(self.ara.clock);
                }
                AraEvent::ReadErrors { source, count } => {
                    self.plugins.log(format!(
                        "ARA [{}] could not read {count} blocks of source {}",
                        plugin.id, source.0
                    ));
                }
                AraEvent::Log(text) => self.plugins.log(format!("ARA [{}] {text}", plugin.id)),
                AraEvent::Playback(request) => self.ara_queue_request(request),
                AraEvent::ArchiveProgress(_) => {}
            }
        }
    }

    /// The plugin said `edits` changed: unless the report says the signal is the same, their
    /// generation goes up (their saved render is out of date), and the archive is due.
    fn ara_changed(
        &mut self,
        plugin: &PluginRef,
        s: &mut Session,
        edits: Vec<AraEditId>,
        flags: i32,
        range: Option<(f64, f64)>,
    ) {
        s.dirty_since.get_or_insert(self.ara.clock);
        if flags & SIGNAL_UNCHANGED != 0 {
            return;
        }
        // The scheduler learns of the report in source frames; a region's range is in playback
        // time and is taken as the whole edit.
        let rate = f64::from(self.doc().sample_rate);
        let frames = range
            .map(|(a, b)| (a * rate).floor().max(0.0) as u64..(b * rate).ceil().max(0.0) as u64);
        for edit in edits {
            if self
                .doc()
                .ara
                .edits
                .get(&edit)
                .is_some_and(|e| &e.plugin == plugin)
            {
                s.jobs.triggers.push(crate::ara_sched::Trigger {
                    edit,
                    range: frames.clone(),
                    at: self.ara.clock,
                });
                self.ara_data_sync(AraCommand::Touch { edit });
            }
        }
    }

    /// Applies a data sync (not an undo step) to the document.
    fn ara_data_sync(&mut self, command: AraCommand) -> bool {
        match self.document.apply(Command::Ara(command), &self.registry) {
            Ok(ops) => {
                if !ops.is_empty() {
                    self.sync_ops(&ops);
                }
                true
            }
            Err(e) => {
                self.plugins.log(format!("ARA: {e}"));
                false
            }
        }
    }

    // ------------------------------------------------------------------ the state machine

    /// Takes one step of a session; true when something happened that may allow another.
    fn ara_step(&mut self, plugin: &PluginRef, s: &mut Session) -> bool {
        // Opening in a process of its own.
        if let Some(pending) = s.opening.as_mut() {
            return match pending.poll() {
                None => false,
                Some(Ok(doc)) => {
                    s.opening = None;
                    self.ara_opened(plugin, s, Box::new(doc));
                    true
                }
                Some(Err(e)) => {
                    s.opening = None;
                    self.ara_failed(plugin, s, e.to_string());
                    true
                }
            };
        }
        if s.doc.is_none() {
            if s.state == AraSessionState::Starting {
                self.ara_open_document(plugin, s);
                return s.state != AraSessionState::Starting
                    || s.doc.is_some()
                    || s.opening.is_some();
            }
            return self.ara_reload_by_itself(plugin, s);
        }
        // A process that ended.
        let lost = s.doc.as_ref().is_some_and(|d| d.is_lost());
        if lost {
            let reason = s
                .doc
                .as_ref()
                .and_then(|d| d.lost_reason())
                .unwrap_or_else(|| "the plugin's process ended".to_string());
            self.ara_lost(plugin, s, reason);
            return false;
        }
        // The answer of the call that is out.
        if let Some((id, _)) = &s.call {
            let id = *id;
            let answer = s.doc.as_mut().and_then(|d| d.poll_call(id));
            let Some(answer) = answer else { return false };
            let Some((_, call)) = s.call.take() else {
                return false;
            };
            self.ara_answered(plugin, s, call, answer);
            return true;
        }
        if s.state != AraSessionState::Ready {
            return false;
        }
        self.ara_next_call(plugin, s)
    }

    /// Starts what is due next on a Ready session with no call out; true when a call went out.
    fn ara_next_call(&mut self, plugin: &PluginRef, s: &mut Session) -> bool {
        let Some(desired) = s.desired.clone() else {
            return false;
        };
        // The project's rate, or a folder a plugin in its own process cannot read, changed: the
        // session starts again from the archive it hands over now.
        let root = self.bundle_root().map(std::path::Path::to_path_buf);
        let moved = !s.folders.is_empty()
            && root
                .as_ref()
                .is_some_and(|r| !s.folders.iter().any(|f| r.starts_with(f)));
        if (s.rate != self.doc().sample_rate || moved) && !s.restart {
            s.restart = true;
        }
        if s.restart {
            return self.ara_start_store(s, AfterStore::Restart);
        }
        // The plugin must not lose a region that a render instance holds, nor a source it reads:
        // the render side is parked before the graph or a source's audio changes.
        if self.ara_render_to_park(s) {
            let replaced = desired.sources.iter().any(|(id, src)| {
                !src.dormant
                    && s.told
                        .get(id)
                        .is_some_and(|before| *before != file_name(src))
            });
            let graph_changes = s
                .doc
                .as_ref()
                .is_some_and(|d| !plan(d.graph(), &desired).is_empty());
            if replaced || graph_changes {
                self.ara_park_render(s);
            }
        }
        // The editor lets go of what the next edit cycle destroys before it is sent.
        if s.editor.is_ready()
            && s.doc
                .as_ref()
                .is_some_and(|d| !plan(d.graph(), &desired).is_empty())
        {
            self.ara_editor_before_apply(plugin, s, &desired);
        }
        let Some(doc) = s.doc.as_mut() else {
            return false;
        };
        // A source whose audio was replaced is read again from the start: its access goes off
        // for the change and back on after it.
        let replaced: Vec<SourceId> = desired
            .sources
            .iter()
            .filter(|(id, src)| {
                !src.dormant
                    && s.told
                        .get(id)
                        .is_some_and(|before| *before != file_name(src))
            })
            .map(|(id, _)| *id)
            .collect();
        if let Some(id) = replaced.iter().copied().find(|id| s.access.contains(id)) {
            let call = doc.begin_set_access(id, false);
            s.call = Some((call, Call::Access(id, false)));
            return true;
        }
        let mut ops = plan(doc.graph(), &desired);
        if !ops.is_empty() {
            for id in &replaced {
                let put = ops
                    .iter()
                    .position(|op| matches!(op, GraphOp::PutSource { id: i, .. } if i == id));
                let told = ops
                    .iter()
                    .any(|op| matches!(op, GraphOp::SourceContentChanged { id: i } if i == id));
                if let (Some(at), false) = (put, told) {
                    ops.insert(at + 1, GraphOp::SourceContentChanged { id: *id });
                    s.stats.source_updates += 1;
                } else if told {
                    s.stats.source_updates += 1;
                }
            }
            let call = doc.begin_apply(ops);
            s.call = Some((call, Call::Apply));
            return true;
        }
        // Sample access is on for every source the plugin may read.
        let off = doc
            .graph()
            .sources
            .iter()
            .find(|(id, src)| !src.dormant && !s.access.contains(id) && !s.refused.contains(id))
            .map(|(id, _)| *id);
        if let Some(id) = off {
            let call = doc.begin_set_access(id, true);
            s.call = Some((call, Call::Access(id, true)));
            return true;
        }
        // The archive: a save wants it now, a change waits for a quiet moment.
        let due = s.force_store
            || s.dirty_since
                .is_some_and(|t| self.ara.clock - t >= ARA_QUIET_SECS);
        if due {
            return self.ara_start_store(s, AfterStore::Nothing);
        }
        false
    }

    /// Asks the plugin for its archive; true when the request went out.
    fn ara_start_store(&mut self, s: &mut Session, then: AfterStore) -> bool {
        let Some(doc) = s.doc.as_mut() else {
            return false;
        };
        s.dirty_since = None;
        s.stats.stores += 1;
        let call = doc.begin_store();
        s.call = Some((
            call,
            Call::Store(Store {
                epoch: s.epoch,
                then,
            }),
        ));
        true
    }

    /// What a call answered.
    fn ara_answered(
        &mut self,
        plugin: &PluginRef,
        s: &mut Session,
        call: Call,
        answer: Result<AraAnswer, AraError>,
    ) {
        let answer = match answer {
            Err(AraError::Lost(reason)) => return self.ara_lost(plugin, s, reason),
            other => other,
        };
        match (call, answer) {
            (Call::Apply, Ok(AraAnswer::Applied(outcome))) => {
                s.stats.cycles += 1;
                for id in &outcome.access_off {
                    s.access.remove(id);
                }
                self.ara_told(s);
            }
            (Call::Restore, Ok(AraAnswer::Applied(outcome))) => {
                s.stats.restores += 1;
                for id in &outcome.access_off {
                    s.access.remove(id);
                }
                self.ara_told(s);
                s.state = AraSessionState::Ready;
                self.ara_log(plugin, &s.state);
            }
            (Call::Access(id, on), Ok(_)) => {
                s.stats.access_changes += 1;
                if on {
                    s.access.insert(id);
                } else {
                    s.access.remove(&id);
                }
            }
            (Call::Access(id, true), Err(e)) => {
                // The plugin does not take the source: not asked again.
                s.refused.insert(id);
                self.plugins
                    .log(format!("ARA [{}] sample access refused: {e}", plugin.id));
            }
            (Call::Access(id, false), Err(e)) => {
                s.access.remove(&id);
                self.plugins
                    .log(format!("ARA [{}] sample access refused: {e}", plugin.id));
            }
            (Call::Store(store), Ok(AraAnswer::Archive(bytes))) => {
                if store.epoch == s.epoch {
                    let stored = self.ara_store_archive(plugin, s, bytes);
                    if s.force_store {
                        s.force_store = false;
                        s.forced = Some(stored);
                    }
                    if store.then == AfterStore::Restart {
                        self.ara_restart(plugin, s);
                    }
                } else if s.force_store {
                    // A request from before a restart: the save asks again.
                }
            }
            (Call::Store(store), Err(e)) => {
                self.plugins.log(format!(
                    "ARA [{}] cannot capture its archive: {e}",
                    plugin.id
                ));
                if s.force_store {
                    s.force_store = false;
                    s.forced = Some(false);
                }
                if store.then == AfterStore::Restart {
                    // The last captured archive is what the new process restores.
                    self.ara_restart(plugin, s);
                }
            }
            (_, Err(e)) => self.ara_failed(plugin, s, e.to_string()),
            (_, Ok(_)) => {}
        }
    }

    /// Records the audio files the plugin now holds.
    fn ara_told(&mut self, s: &mut Session) {
        let Some(doc) = s.doc.as_ref() else { return };
        let graph = doc.graph();
        s.told = graph
            .sources
            .iter()
            .map(|(id, src)| (*id, file_name(src)))
            .collect();
        s.access
            .retain(|id| graph.sources.get(id).is_some_and(|x| !x.dormant));
        s.progress.retain(|id, _| graph.sources.contains_key(id));
    }

    /// The plugin cannot go on (it refused to start, to restore or an edit cycle): the archive of
    /// the project stays, nothing is captured over it, RELOAD tries again.
    fn ara_failed(&mut self, plugin: &PluginRef, s: &mut Session, reason: String) {
        self.ara_release_render(s);
        s.forget_plugin();
        s.state = AraSessionState::Failed(reason.clone());
        self.ara_log(plugin, &s.state);
        self.report(format!(
            "{} could not follow the song: {reason}. The project keeps its last ARA edits; RELOAD tries again.",
            self.ara_name(plugin)
        ));
    }

    /// The plugin's process ended.
    fn ara_lost(&mut self, plugin: &PluginRef, s: &mut Session, reason: String) {
        let starting = matches!(
            s.state,
            AraSessionState::Starting | AraSessionState::Restoring
        );
        self.ara_release_render(s);
        s.forget_plugin();
        if starting {
            s.state = AraSessionState::Failed(reason.clone());
            self.report(format!(
                "{} ended while it restored the song's ARA edits: {reason}. The project keeps its last ARA edits; RELOAD tries again.",
                self.ara_name(plugin)
            ));
        } else {
            s.state = AraSessionState::Crashed(reason.clone());
            // One reload by itself after a crash; one that follows within the window stays
            // crashed until RELOAD, which gives the allowance back.
            let now = self.ara.clock;
            let again = s
                .auto_reload
                .is_some_and(|at| now - at < CRASH_RELOAD_WINDOW_SECS);
            s.auto_due = (!again).then_some(now + AUTO_RELOAD_DELAY_SECS);
            let name = self.ara_name(plugin);
            if again {
                self.report(format!(
                    "{name} ended again: {reason}. The clips play their last renders; RELOAD restores the last captured ARA edits (changes since then are lost)."
                ));
            } else {
                self.report(format!(
                    "{name} ended: {reason}. The clips play their last renders; it reloads the last captured ARA edits by itself (changes since then are lost)."
                ));
            }
        }
        self.ara_log(plugin, &s.state);
    }

    fn ara_name(&self, plugin: &PluginRef) -> String {
        self.doc()
            .ara
            .session(plugin)
            .map(|x| x.info.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| plugin.id.clone())
    }

    // ------------------------------------------------------------------ start and restart

    /// RELOAD: a crashed or failed session starts again (a new process, the last captured
    /// archive restored). False when the session is not in a state that has anything to
    /// reload.
    pub fn ara_reload(&mut self, plugin: &PluginRef) -> bool {
        let Some(mut s) = self.ara.sessions.remove(plugin) else {
            return false;
        };
        let reloadable = matches!(
            s.state,
            AraSessionState::Failed(_) | AraSessionState::Crashed(_) | AraSessionState::Missing
        );
        if reloadable {
            s.auto_due = None;
            s.auto_reload = None;
            self.ara_start_again(plugin, &mut s);
        }
        self.ara.sessions.insert(plugin.clone(), s);
        if reloadable {
            self.ara_drive_all();
        }
        reloadable
    }

    /// Resolves the plugin again and starts the session over from the archive the project holds.
    fn ara_start_again(&mut self, plugin: &PluginRef, s: &mut Session) {
        let info = self
            .doc()
            .ara
            .session(plugin)
            .map(|x| x.info.clone())
            .unwrap_or_default();
        s.resolved = self.ara_resolve(plugin, &info);
        self.ara_restart(plugin, s);
    }

    /// A crashed session whose reload by itself is due (a few seconds after the crash: the chip
    /// shows CRASHED meanwhile) starts again, once. True when it did.
    fn ara_reload_by_itself(&mut self, plugin: &PluginRef, s: &mut Session) -> bool {
        let due = matches!(s.state, AraSessionState::Crashed(_))
            && s.auto_due.is_some_and(|at| self.ara.clock >= at);
        if !due {
            return false;
        }
        s.auto_due = None;
        s.auto_reload = Some(self.ara.clock);
        self.plugins.log(format!(
            "ARA [{}] reloading it once from its last captured edits",
            self.ara_name(plugin)
        ));
        self.ara_start_again(plugin, s);
        true
    }

    /// Ends the plugin's side of the session and starts it again from the archive the project
    /// holds.
    fn ara_restart(&mut self, plugin: &PluginRef, s: &mut Session) {
        self.ara_release_render(s);
        if let Some(doc) = s.doc.as_mut() {
            let _ = doc.begin_close();
        }
        s.forget_plugin();
        s.state = if s.resolved.is_some() {
            AraSessionState::Starting
        } else {
            AraSessionState::Missing
        };
        self.ara_log(plugin, &s.state);
    }

    /// Opens the plugin's document: in a process of its own with the sandbox on, in this one with
    /// it off. A document in this process is ready at once; one in a process of its own is
    /// polled by the next steps.
    fn ara_open_document(&mut self, plugin: &PluginRef, s: &mut Session) {
        let Some(resolved) = s.resolved.clone() else {
            s.state = AraSessionState::Missing;
            return;
        };
        if resolved.format != PluginFormat::Vst3 {
            return self.ara_failed(plugin, s, "ARA needs a VST3 plugin".to_string());
        }
        let name = {
            let title = self.doc().info.title.trim();
            if title.is_empty() {
                "Atomik Rack project".to_string()
            } else {
                title.to_string()
            }
        };
        let rate = self.doc().sample_rate;
        s.rate = rate;
        s.stats.starts += 1;
        #[cfg(test)]
        if let Some(open) = self.ara.open_with.as_mut()
            && let Some(result) = open(&resolved)
        {
            return match result {
                Ok(doc) => self.ara_opened(plugin, s, doc),
                Err(e) => self.ara_failed(plugin, s, e.to_string()),
            };
        }
        if let Some(sandbox) = self.plugins.host.vst3_sandbox() {
            let config = AraOpenConfig {
                name,
                rate,
                folders: self
                    .bundle_root()
                    .map(|r| vec![r.to_path_buf()])
                    .unwrap_or_default(),
            };
            match sandbox.begin_open_ara_document(&resolved, &config) {
                Ok(pending) => {
                    s.folders = config.folders;
                    s.opening = Some(pending);
                }
                Err(e) => self.ara_failed(plugin, s, e.to_string()),
            }
            return;
        }
        s.folders.clear();
        let opened = match self.plugins.host.vst3_backend() {
            Some(backend) => backend
                .open_ara_factory(&resolved)
                .map_err(|e| AraError::Refused(e.to_string()))
                .and_then(|handle| {
                    LocalAraDocument::open(handle, &name, rate, Arc::new(FileOpener))
                }),
            None => Err(AraError::Refused(
                "this host cannot run ARA plugins".to_string(),
            )),
        };
        match opened {
            Ok(doc) => self.ara_opened(plugin, s, Box::new(doc)),
            Err(e) => self.ara_failed(plugin, s, e.to_string()),
        }
    }

    /// The plugin's document is open: the saved archive is restored into the graph, or, with no
    /// archive yet, the session is ready.
    fn ara_opened(&mut self, plugin: &PluginRef, s: &mut Session, mut doc: Box<dyn AraDocument>) {
        let session = self.doc().ara.session(plugin).cloned();
        let archive = session.as_ref().and_then(|x| x.archive.clone());
        let archive_id = session
            .as_ref()
            .map(|x| x.info.archive_id.clone())
            .unwrap_or_default();
        let Some(blob) = archive else {
            s.doc = Some(doc);
            s.state = AraSessionState::Ready;
            self.ara_log(plugin, &s.state);
            return;
        };
        let bytes = match self.bundle_clone().map(|b| b.read_blob(&blob.hash)) {
            Some(Ok(bytes)) => bytes,
            Some(Err(e)) => {
                return self.ara_failed(
                    plugin,
                    s,
                    format!("the archive file {}.ara cannot be read: {e}", blob.hash),
                );
            }
            None => {
                return self.ara_failed(
                    plugin,
                    s,
                    "the project has no folder for its archive".to_string(),
                );
            }
        };
        let ops = plan(
            doc.graph(),
            &s.desired
                .as_ref()
                .map(GraphSpec::without_hints)
                .unwrap_or_default(),
        );
        s.epoch += 1;
        let call = doc.begin_restore(ops, bytes, archive_id);
        s.doc = Some(doc);
        s.call = Some((call, Call::Restore));
        s.state = AraSessionState::Restoring;
        self.ara_log(plugin, &s.state);
    }

    // ------------------------------------------------------------------ the archive

    /// Stores the archive the plugin handed over as a file of the bundle and records it in the
    /// document when it differs from the one the project holds. True when the project holds
    /// this archive now.
    fn ara_store_archive(&mut self, plugin: &PluginRef, s: &mut Session, bytes: Vec<u8>) -> bool {
        let Some(session) = self.doc().ara.session(plugin).cloned() else {
            return false;
        };
        let bundle = match self.import_bundle() {
            Ok(b) => b,
            Err(e) => {
                self.plugins
                    .log(format!("ARA: cannot keep the archive: {e}"));
                return false;
            }
        };
        let hash = match bundle.write_blob(&bytes) {
            Ok(h) => h,
            Err(e) => {
                self.plugins
                    .log(format!("ARA: cannot write the archive: {e}"));
                return false;
            }
        };
        // What the editor shows goes with the archive, when it is open.
        let view = self
            .ara_capture_view(plugin, s)
            .or_else(|| session.view_state.clone());
        if session.archive.as_ref().is_some_and(|a| a.hash == hash)
            && session.view_state.as_deref() == view.as_deref()
        {
            return true;
        }
        if session.archive.as_ref().is_none_or(|a| a.hash != hash) {
            s.stats.archives += 1;
        }
        self.ara_data_sync(AraCommand::SyncArchive {
            plugin: plugin.clone(),
            archive: Some(AraBlob {
                hash,
                bytes: bytes.len() as u64,
            }),
            view_state: view,
        })
    }

    /// Asks one session for its archive and waits for it, bounded; true when the project holds
    /// the plugin's current archive afterwards.
    fn ara_store_now(&mut self, plugin: &PluginRef, s: &mut Session) -> bool {
        if s.doc.is_none() || s.state != AraSessionState::Ready {
            return false;
        }
        s.force_store = true;
        s.forced = None;
        #[allow(
            clippy::disallowed_methods,
            reason = "a wall-clock bound on a wait for a plugin's answer; nothing here is audio"
        )]
        let started = std::time::Instant::now();
        loop {
            self.ara_events(plugin, s);
            for _ in 0..MAX_STEPS {
                if !self.ara_step(plugin, s) {
                    break;
                }
            }
            if let Some(done) = s.forced.take() {
                s.force_store = false;
                return done;
            }
            if s.doc.is_none() || s.not_responding.is_some() || started.elapsed() >= SAVE_WAIT {
                s.force_store = false;
                return false;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Whether a render job is running or waiting for its instance (a headless wait for the
    /// background work goes on while it is).
    pub(super) fn ara_jobs_active(&self) -> bool {
        self.ara.sessions.values().any(|s| s.jobs.active())
    }

    /// Takes the results of the render jobs and starts the next ones: the part of a frame a
    /// headless wait for the background work repeats.
    pub(super) fn ara_poll_jobs(&mut self) {
        self.ara_drive_all();
    }

    /// What a save, an archive, a share, a template and a version ask of the ARA sessions: the
    /// renders are flushed into the project first (see `app_core_ara_flush.rs`), then the archives
    /// are captured. The text of the one notice for what did not finish or was not handed over,
    /// if there is one.
    pub(super) fn ara_save_notice(&mut self) -> Option<String> {
        let unfinished = self.ara_flush_for_save();
        let late = self.ara_capture_for_save();
        let stored = late.iter().all(|(_, held)| *held);
        let names: Vec<String> = late.into_iter().map(|(name, _)| name).collect();
        let archives = (!names.is_empty()).then(|| ara_not_handed_notice(&names, stored));
        let renders = (!unfinished.is_empty()).then(|| flush::ara_unfinished_notice(&unfinished));
        join_save_notices(renders, archives)
    }

    /// Captures the archive of every session for a save, an archive, a share, a template or a
    /// version: asks them all, waits for the slowest (bounded) and returns the plugins that were
    /// alive but did not hand over, with whether the project holds an earlier archive of each.
    /// A session that is not Ready (missing, failed, crashed) keeps the archive it has.
    pub(super) fn ara_capture_for_save(&mut self) -> Vec<(String, bool)> {
        // The plugin holds what the document says before it is asked for an archive of it.
        if self.ara.synced != Some(self.document.revision()) {
            self.ara_sync();
        }
        let mut late = Vec::new();
        let plugins: Vec<PluginRef> = self.ara.sessions.keys().cloned().collect();
        for plugin in plugins {
            let Some(mut s) = self.ara.sessions.remove(&plugin) else {
                continue;
            };
            let live = s.doc.is_some() && s.state == AraSessionState::Ready;
            // A plugin that does not answer is not asked: the archive it last handed over stays.
            let silent = s.not_responding.is_some();
            let done = live && !silent && self.ara_store_now(&plugin, &mut s);
            if live && !done {
                let stored = self
                    .doc()
                    .ara
                    .session(&plugin)
                    .is_some_and(|x| x.archive.is_some());
                late.push((self.ara_name(&plugin), stored));
            }
            self.ara.sessions.insert(plugin, s);
        }
        late
    }

    /// The blobs a copy of the bundle must carry: the archives the project and its history hold.
    pub(super) fn ara_blobs(&self) -> BTreeSet<String> {
        self.document.referenced_blobs()
    }

    /// Brings the plugin archives the document names into the session bundle from the bundle folder
    /// `from` (a template, a recovery snapshot).
    pub(super) fn ara_adopt_blobs(&mut self, from: &std::path::Path) {
        let blobs = self.ara_blobs();
        if blobs.is_empty() {
            return;
        }
        match self.import_bundle() {
            Ok(bundle) => {
                if let Err(e) = bundle.collect_blobs_from(&[from.to_path_buf()], &blobs) {
                    self.plugins
                        .log(format!("ARA: cannot copy the archives: {e}"));
                }
            }
            Err(e) => self
                .plugins
                .log(format!("ARA: cannot copy the archives: {e}")),
        }
    }

    /// The edits of a plugin the document holds (tests).
    #[doc(hidden)]
    pub fn ara_edits_of(&self, plugin: &PluginRef) -> Vec<(AraEditId, AraEdit)> {
        self.doc()
            .ara
            .edits
            .iter()
            .filter(|(_, e)| &e.plugin == plugin)
            .map(|(id, e)| (*id, e.clone()))
            .collect()
    }
}
