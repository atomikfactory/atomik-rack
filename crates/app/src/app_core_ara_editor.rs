//! The plugin's editor in the app core: the editor instance, its window, the selection, the
//! transport the plugin asks for and its audition sound.
//!
//! # The editor instance
//!
//! A session has at most one editor instance: a detached instance of the plugin bound to the
//! session's document with the editor renderer and editor view roles, made when the editor is
//! first opened ([`AppCore::ara_open_editor`]; a plugin in its own process starts without
//! holding a frame up). It is in no device and no engine. While the editor is open it is
//! active and a thread of the app runs it (`ara_monitor.rs`: the plugin's playhead, its sound);
//! when the editor closes the thread ends, the instance is deactivated and waits for the next
//! time. It ends with the session, before the document closes.
//!
//! * **Scope.** The editor renderer is told the sequences (tracks) of the plugin's graph, and
//!   only sequences: the interface asks a host not to mix region calls and sequence calls on
//!   one editor renderer. The scope follows the graph; before an edit cycle that destroys a
//!   sequence, the sequence is let go of first.
//! * **Window.** Through the plugin's own process where it has one (the app window is the
//!   owner; in the app window's frame where the dock setting is on and the system can), in a
//!   window of the app where the plugin lives in this process. The window state is the plugin
//!   devices' (`plugins.windows`), under a key of the editor's own, so the dock, the resize and
//!   the close paths are the same.
//! * **Selection.** While the editor is open, the arrangement's selection (the selected clips
//!   of the plugin's edits as regions, the selected tracks and the tracks of a selected lane
//!   range as sequences, the lane range as a time range) is sent to the plugin when it
//!   changes, at most once per frame, and again each time the editor opens, an empty selection
//!   included.
//! * **Transport.** The plugin's requests to start, stop and move the transport and set the
//!   cycle move the app's transport, unless the setting says they may not (Settings > Plugins,
//!   on by default). Requests are collected while the sessions are polled and carried out
//!   after, with the sessions back in place.
//! * **Audition.** The sound the plugin makes while the song is stopped reaches the preview
//!   voice when it is free (a browser preview or the speaker tool owns it otherwise: the newest
//!   user wins). A bounce never hears it; the voice is live only.

use super::*;
use crate::app_core::plugins::WindowState;
use crate::ara_monitor::{Monitor, Published, Tempo};
use atomik_core::PPQ;
use atomik_device_sdk::RunMode;
use atomik_engine::{PreviewMonitor, preview_channel};
use atomik_model::ClipContent;
use atomik_model::DeviceKey;
use atomik_plugin_ara::{PlaybackRequest, RegionId, SequenceId};
use atomik_plugin_host::{
    AraBinding, AraRoles, AraSelection, DetachedProcessor, DetachedTicket, InstanceId,
    InstantiateOptions, InstantiateRequest,
};
use atomik_ui::TransportAction;
use jobs::{LEAVE_WAIT_LOST, STOP_WAIT};

/// Where the editor of a session is, for the arrangement's menus and the tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AraEditorState {
    /// Not open (the instance may still be there, idle).
    Closed,
    /// The plugin is starting.
    Starting,
    /// The window was asked for and is not open yet (a plugin may show its own dialogs first).
    Opening,
    /// Open.
    Open,
    /// The instance could not be made; why.
    Failed(String),
}

/// How many regions and sequences a selection holds, and its time range in seconds.
pub type SelectionCounts = (usize, usize, Option<(f64, f64)>);

/// What an editor is asked to open for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AraEditorTarget {
    /// The edit of this id.
    Edit(AraEditId),
    /// The edit this clip points at; the clip is selected there.
    Clip(ClipId),
}

/// The editor instance of a session.
#[derive(Default)]
pub(super) enum Slot {
    /// None yet.
    #[default]
    None,
    /// The plugin is starting.
    Creating(DetachedTicket),
    /// Made.
    Ready(Inst),
    /// It could not be made (why): not asked again until the session starts again.
    Failed(String),
}

/// A made editor instance.
pub(super) struct Inst {
    id: InstanceId,
    /// The thread that runs the instance while the editor is open.
    monitor: Option<Monitor>,
    /// The monitor was asked to end: the instance is deactivated when it has.
    stopping: bool,
    /// The preview stream that carries the plugin's sound, while it is ours.
    voice: Option<PreviewMonitor>,
}

/// What a session's editor holds.
#[derive(Default)]
pub(super) struct Editor {
    pub(super) slot: Slot,
    /// The editor is wanted open (asked for and not closed).
    wanted: bool,
    /// The window was asked for since the editor was wanted.
    shown: bool,
    /// The sequences the editor renderer was told.
    scope: Option<Vec<SequenceId>>,
    /// The selection the editor view was told.
    selection: Option<AraSelection>,
    /// The frame the selection was last compared at.
    selection_frame: Option<u64>,
    /// The key the window state is kept under, once the instance exists.
    window: Option<DeviceKey>,
    /// The tempo map the monitor reads, with the document revision it was made at.
    tempo: Option<(u64, Tempo)>,
    /// The instance is being made with the view state the project holds (a plugin that cannot
    /// restore it is asked again without it).
    with_view: bool,
    /// The view state the project holds is not used any more (the plugin refused it).
    no_view: bool,
}

impl Editor {
    /// Whether an editor instance exists (made and not ended).
    pub(super) fn is_ready(&self) -> bool {
        matches!(self.slot, Slot::Ready(_))
    }
}

/// The key the editor's window state is kept under: the plugin devices' own maps (windows, dock
/// frames) are keyed by a device, and the editor is none.
pub(super) fn window_key(plugin: &PluginRef) -> DeviceKey {
    DeviceKey(format!("ara-editor:{}", plugin.id))
}

impl<S: EngineSink> AppCore<S> {
    // ------------------------------------------------------------------ questions

    /// Where the editor of `plugin`'s session is.
    pub fn ara_editor_state(&self, plugin: &PluginRef) -> AraEditorState {
        let Some(s) = self.ara.sessions.get(plugin) else {
            return AraEditorState::Closed;
        };
        match &s.editor.slot {
            Slot::Failed(why) => AraEditorState::Failed(why.clone()),
            Slot::Creating(_) if s.editor.wanted => AraEditorState::Starting,
            _ if !s.editor.wanted => AraEditorState::Closed,
            Slot::Ready(inst) if inst.monitor.is_none() => AraEditorState::Starting,
            _ => match self.ara_window_state(&window_key(plugin)) {
                WindowState::Open => AraEditorState::Open,
                WindowState::Opening => AraEditorState::Opening,
                // A plugin with no window of its own: the editor is its audio side.
                WindowState::None if s.editor.shown => AraEditorState::Open,
                WindowState::None => AraEditorState::Starting,
            },
        }
    }

    /// Whether the editor of `plugin`'s session is wanted open (asked for and not closed).
    pub fn ara_editor_wanted(&self, plugin: &PluginRef) -> bool {
        self.ara
            .sessions
            .get(plugin)
            .is_some_and(|s| s.editor.wanted)
    }

    /// The instance of the editor of `plugin`'s session, once it is made (tests).
    #[doc(hidden)]
    pub fn ara_editor_instance(&self, plugin: &PluginRef) -> Option<InstanceId> {
        match &self.ara.sessions.get(plugin)?.editor.slot {
            Slot::Ready(inst) => Some(inst.id),
            _ => None,
        }
    }

    /// Blocks the editor's monitor thread has processed (tests).
    #[doc(hidden)]
    pub fn ara_monitor_blocks(&self, plugin: &PluginRef) -> Option<u64> {
        match &self.ara.sessions.get(plugin)?.editor.slot {
            Slot::Ready(inst) => inst.monitor.as_ref().map(Monitor::blocks),
            _ => None,
        }
    }

    /// Whether the editor's monitor thread is running (tests).
    #[doc(hidden)]
    pub fn ara_monitor_running(&self, plugin: &PluginRef) -> bool {
        self.ara_monitor_blocks(plugin).is_some()
    }

    /// Lists of events queued for the editor's thread and not taken yet (tests).
    #[doc(hidden)]
    pub fn ara_editor_pending(&self, plugin: &PluginRef) -> usize {
        match self.ara.sessions.get(plugin).map(|s| &s.editor.slot) {
            Some(Slot::Ready(Inst {
                monitor: Some(m), ..
            })) => m.pending_events(),
            _ => 0,
        }
    }

    /// The preview stream the editor's sound plays through is ours now (tests).
    #[doc(hidden)]
    pub fn ara_editor_has_voice(&self, plugin: &PluginRef) -> bool {
        match self.ara.sessions.get(plugin).map(|s| &s.editor.slot) {
            Some(Slot::Ready(inst)) => inst.voice.is_some(),
            _ => false,
        }
    }

    /// Frames of sound the preview voice could not take (tests).
    #[doc(hidden)]
    pub fn ara_monitor_dropped(&self, plugin: &PluginRef) -> u64 {
        match self.ara.sessions.get(plugin).map(|s| &s.editor.slot) {
            Some(Slot::Ready(Inst {
                monitor: Some(m), ..
            })) => m.dropped(),
            _ => 0,
        }
    }

    /// The sequence ids the editor renderer was last told (tests).
    #[doc(hidden)]
    pub fn ara_editor_scope_sent(&self, plugin: &PluginRef) -> Option<Vec<u64>> {
        let scope = self.ara.sessions.get(plugin)?.editor.scope.as_ref()?;
        Some(scope.iter().map(|q| q.0).collect())
    }

    /// The selection the editor view was last told: how many regions and sequences, and the time
    /// range in seconds (tests).
    #[doc(hidden)]
    pub fn ara_editor_selection_sent(&self, plugin: &PluginRef) -> Option<SelectionCounts> {
        let s = self.ara.sessions.get(plugin)?.editor.selection.as_ref()?;
        Some((s.regions.len(), s.sequences.len(), s.range))
    }

    /// How many requests of the plugins for the transport were carried out, and how many the
    /// setting turned away (tests).
    #[doc(hidden)]
    pub fn ara_transport_counts(&self) -> (u64, u64) {
        (self.ara.transport_moves, self.ara.transport_refused)
    }

    /// Whether the editor's thread makes sound the preview voice should carry (tests).
    #[doc(hidden)]
    pub fn ara_monitor_sounding(&self, plugin: &PluginRef) -> bool {
        match self.ara.sessions.get(plugin).map(|s| &s.editor.slot) {
            Some(Slot::Ready(Inst {
                monitor: Some(m), ..
            })) => m.sounding(),
            _ => false,
        }
    }

    /// Queues the events of one block for the editor instance, as its own window would make them
    /// (a parameter the user turned): tests drive the editor with them. False when no monitor
    /// runs.
    #[doc(hidden)]
    pub fn ara_editor_send(
        &mut self,
        plugin: &PluginRef,
        block: Vec<atomik_plugin_host::PluginEvent>,
    ) -> bool {
        match self.ara.sessions.get(plugin).map(|s| &s.editor.slot) {
            Some(Slot::Ready(Inst {
                monitor: Some(m), ..
            })) => {
                m.send_events(block);
                true
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------------ opening and closing

    /// Opens the plugin's editor for an edit, or for the edit a clip points at (the clip is
    /// selected there); asking again raises the window. A plugin that is still starting opens it
    /// when it is ready. False, with the reason told to the user, when there is nothing to open:
    /// the clip has no edit or the plugin is not running.
    pub fn ara_open_editor(&mut self, target: AraEditorTarget) -> bool {
        let edit = match target {
            AraEditorTarget::Edit(id) => Some(id),
            AraEditorTarget::Clip(clip) => {
                self.doc()
                    .song
                    .clip(clip)
                    .and_then(|(_, _, c)| match &c.content {
                        ClipContent::Audio(a) => a.ara,
                        _ => None,
                    })
            }
        };
        let plugin = edit.and_then(|e| self.doc().ara.edits.get(&e).map(|e| e.plugin.clone()));
        let Some(plugin) = plugin else {
            self.reject("this clip is not edited by an ARA plugin".to_string());
            return false;
        };
        let state = self.ara_session_state(&plugin);
        // A plugin that is still starting opens its editor as soon as it is ready.
        let waiting = matches!(
            state,
            Some(AraSessionState::Starting | AraSessionState::Restoring)
        );
        if state != Some(AraSessionState::Ready) && !waiting {
            let name = self.ara_name(&plugin);
            let why = match state {
                Some(AraSessionState::Failed(why) | AraSessionState::Crashed(why)) => {
                    format!("{name} is not running: {why}")
                }
                Some(AraSessionState::Missing) => format!("{name} is not installed"),
                _ => format!("{name} is starting: try again in a moment"),
            };
            self.reject(why);
            return false;
        }
        if let AraEditorTarget::Clip(clip) = target
            && !self.arrangement.selected_clips().contains(&clip)
        {
            self.arrangement.set_selected_clips(&[clip]);
        }
        if let Some(s) = self.ara.sessions.get_mut(&plugin) {
            if matches!(s.editor.slot, Slot::Failed(_)) {
                s.editor.slot = Slot::None;
            }
            // Asking again raises the window of an editor that is open.
            if s.editor.wanted && s.editor.shown {
                s.editor.shown = false;
            }
            s.editor.wanted = true;
        }
        self.ara_drive_all();
        true
    }

    /// Closes the plugin's editor: the window, the thread that runs it and the sound it made.
    /// The instance stays, idle, for the next time.
    pub fn ara_close_editor(&mut self, plugin: &PluginRef) {
        let Some(s) = self.ara.sessions.get_mut(plugin) else {
            return;
        };
        s.editor.wanted = false;
        s.editor.shown = false;
        let key = window_key(plugin);
        self.ara_close_window(&key);
        self.ara_drive_all();
    }

    // ------------------------------------------------------------------ the frame

    /// The per-frame work of a session's editor (see the module docs).
    pub(super) fn ara_editor(&mut self, plugin: &PluginRef, s: &mut Session) {
        let usable = s.state == AraSessionState::Ready && s.doc.is_some() && s.resolved.is_some();
        if !usable {
            if !matches!(s.editor.slot, Slot::None) {
                self.ara_release_editor(s);
            }
            return;
        }
        match std::mem::take(&mut s.editor.slot) {
            Slot::None => {
                if s.editor.wanted {
                    self.ara_editor_create(plugin, s);
                }
            }
            Slot::Creating(ticket) => {
                match self.plugins.host.manager().poll_create_detached(ticket) {
                    None => s.editor.slot = Slot::Creating(ticket),
                    Some(Ok(handle)) => {
                        let key = window_key(plugin);
                        self.ara
                            .editor_keys
                            .insert(key.clone(), (plugin.clone(), handle.id));
                        s.editor.window = Some(key);
                        s.editor.slot = Slot::Ready(Inst {
                            id: handle.id,
                            monitor: None,
                            stopping: false,
                            voice: None,
                        });
                        s.editor.scope = None;
                        s.editor.selection = None;
                    }
                    Some(Err(e)) if s.editor.with_view => {
                        // The saved view is not restorable: open the editor without it.
                        self.plugins.log(format!(
                            "ARA [{}] the editor could not restore its view ({e}): opening it without",
                            plugin.id
                        ));
                        s.editor.no_view = true;
                        s.editor.with_view = false;
                    }
                    Some(Err(e)) => {
                        let why = e.to_string();
                        self.plugins.log(format!(
                            "ARA [{}] the editor could not start: {why}",
                            plugin.id
                        ));
                        self.report(format!(
                            "{} could not open its editor: {why}",
                            self.ara_name(plugin)
                        ));
                        s.editor.wanted = false;
                        s.editor.slot = Slot::Failed(why);
                    }
                }
            }
            Slot::Failed(why) => s.editor.slot = Slot::Failed(why),
            ready @ Slot::Ready(_) => {
                s.editor.slot = ready;
                self.ara_editor_ready(plugin, s);
            }
        }
    }

    /// Starts making the editor instance.
    fn ara_editor_create(&mut self, plugin: &PluginRef, s: &mut Session) {
        let (Some(resolved), Some(doc)) = (s.resolved.clone(), s.doc.as_ref()) else {
            return;
        };
        // The view the editor had when it was last closed or saved: zoom, scroll, what is shown.
        let view = self
            .doc()
            .ara
            .session(plugin)
            .and_then(|x| x.view_state.as_deref().cloned())
            .filter(|_| !s.editor.no_view);
        s.editor.with_view = view.is_some();
        let request = InstantiateRequest {
            plugin: resolved,
            state: view,
            sample_rate: f64::from(self.doc().sample_rate),
            mode: RunMode::Realtime,
            pinned: false,
            powered: true,
        };
        let options = InstantiateOptions {
            ara: Some(AraBinding {
                document: doc.id(),
                known: AraRoles::ALL,
                assigned: AraRoles::EDITOR_RENDERER | AraRoles::EDITOR_VIEW,
            }),
        };
        match self
            .plugins
            .host
            .manager()
            .begin_create_detached(&request, options)
        {
            Ok(ticket) => s.editor.slot = Slot::Creating(ticket),
            Err(e) => {
                let why = e.to_string();
                self.report(format!(
                    "{} could not open its editor: {why}",
                    self.ara_name(plugin)
                ));
                s.editor.wanted = false;
                s.editor.slot = Slot::Failed(why);
            }
        }
    }

    /// The work of a made instance.
    fn ara_editor_ready(&mut self, plugin: &PluginRef, s: &mut Session) {
        let key = window_key(plugin);
        // The user closed the window (or the plugin did): the editor is over.
        if s.editor.wanted
            && s.editor.shown
            && self.ara_window_state(&key) == WindowState::None
            && self.ara_editor_has_window(s)
        {
            s.editor.wanted = false;
            s.editor.shown = false;
        }
        let wanted = s.editor.wanted;
        let Slot::Ready(inst) = &mut s.editor.slot else {
            return;
        };
        // A monitor that ended by itself (the plugin failed a block) leaves the editor idle.
        if let Some(m) = &inst.monitor
            && m.finished()
            && !inst.stopping
        {
            let why = m
                .failure()
                .unwrap_or_else(|| "the editor's thread ended".to_string());
            self.plugins
                .log(format!("ARA [{}] the editor stopped: {why}", plugin.id));
            inst.stopping = true;
        }
        if !wanted && inst.monitor.is_some() && !inst.stopping {
            if let Some(m) = &inst.monitor {
                m.ask_stop();
            }
            inst.stopping = true;
        }
        if inst.stopping {
            self.ara_editor_finish_stop(plugin, s);
        }
        let Slot::Ready(inst) = &mut s.editor.slot else {
            return;
        };
        if !wanted {
            return;
        }
        // Start: the instance is active and the thread runs it.
        if inst.monitor.is_none() && !inst.stopping {
            let id = inst.id;
            let first = self.ara_published(s);
            let started = (|| -> Result<Monitor, String> {
                let processor = self
                    .plugins
                    .host
                    .manager()
                    .activate_detached(id, RunMode::Realtime)
                    .map_err(|e| e.to_string())?;
                Monitor::spawn(processor, first).map_err(|e| e.to_string())
            })();
            match started {
                Ok(monitor) => {
                    if let Slot::Ready(inst) = &mut s.editor.slot {
                        inst.monitor = Some(monitor);
                    }
                    s.stats.monitors += 1;
                    s.editor.scope = None;
                    s.editor.selection = None;
                    s.editor.selection_frame = None;
                }
                Err(why) => {
                    self.plugins.log(format!(
                        "ARA [{}] the editor could not run: {why}",
                        plugin.id
                    ));
                    self.report(format!(
                        "{} could not open its editor: {why}",
                        self.ara_name(plugin)
                    ));
                    s.editor.wanted = false;
                    return;
                }
            }
        }
        self.ara_editor_scope(plugin, s);
        if !s.editor.shown {
            s.editor.shown = true;
            self.ara_editor_show(plugin, s);
        }
        self.ara_editor_selection(plugin, s);
        self.ara_editor_transport(s);
        self.ara_editor_voice(s);
    }

    /// Whether the editor has a window of its own to wait for (a plugin without an editor
    /// window runs its audio side only).
    fn ara_editor_has_window(&self, s: &Session) -> bool {
        match &s.editor.slot {
            Slot::Ready(inst) => self.plugins.host.manager_ref().has_gui(inst.id),
            _ => false,
        }
    }

    /// Asks for the window of the editor.
    fn ara_editor_show(&mut self, plugin: &PluginRef, s: &mut Session) {
        let Slot::Ready(inst) = &s.editor.slot else {
            return;
        };
        let id = inst.id;
        let title = format!("{} (ARA)", self.ara_name(plugin));
        let key = window_key(plugin);
        if !self.ara_show_window(&key, id, title) {
            // A plugin without an editor window: its audio side runs all the same, and the
            // session says so once.
            self.plugins.log(format!(
                "ARA [{}] has no editor window; its audio side runs",
                plugin.id
            ));
        }
    }

    /// Takes the processor back from a monitor that was asked to end, and deactivates the
    /// instance.
    fn ara_editor_finish_stop(&mut self, plugin: &PluginRef, s: &mut Session) {
        let Slot::Ready(inst) = &mut s.editor.slot else {
            return;
        };
        let Some(monitor) = inst.monitor.as_mut() else {
            inst.stopping = false;
            return;
        };
        let Some(processor) = monitor.take_processor() else {
            return;
        };
        inst.monitor = None;
        inst.stopping = false;
        if let Some(voice) = inst.voice.take()
            && !voice.is_abandoned()
            && !voice.is_done()
        {
            let _ = self.sink.preview_stop();
        }
        let id = inst.id;
        if let Err(e) = self
            .plugins
            .host
            .manager()
            .deactivate_detached(id, processor)
        {
            self.plugins.log(format!(
                "ARA [{}] the editor could not be deactivated: {e}",
                plugin.id
            ));
        } else {
            // The editor is closed: what it showed goes with the project.
            self.ara_keep_view(plugin, s);
        }
    }

    /// The editor instance's own state, which holds only its view settings (nothing when there
    /// is no instance, it does not answer, or the state is empty or too large).
    pub(super) fn ara_capture_view(
        &mut self,
        plugin: &PluginRef,
        s: &Session,
    ) -> Option<std::sync::Arc<atomik_device_sdk::PluginStateBlob>> {
        let Slot::Ready(inst) = &s.editor.slot else {
            return None;
        };
        match self.plugins.host.manager().capture_state(inst.id) {
            Ok(blob)
                if !blob.0.is_empty()
                    && blob.0.len() as u64 <= atomik_model::MAX_INLINE_STATE_BYTES =>
            {
                Some(std::sync::Arc::new(blob))
            }
            Ok(_) => None,
            Err(e) => {
                self.plugins.log(format!(
                    "ARA [{}] the editor's view could not be captured: {e}",
                    plugin.id
                ));
                None
            }
        }
    }

    /// Records the editor's view in the project next to the archive it holds, when it changed.
    fn ara_keep_view(&mut self, plugin: &PluginRef, s: &Session) {
        let Some(view) = self.ara_capture_view(plugin, s) else {
            return;
        };
        let Some(session) = self.doc().ara.session(plugin) else {
            return;
        };
        if session.view_state.as_deref() == Some(&*view) {
            return;
        }
        let command = AraCommand::SyncArchive {
            plugin: plugin.clone(),
            archive: session.archive.clone(),
            view_state: Some(view),
        };
        self.ara_data_sync(command);
    }

    // ------------------------------------------------------------------ scope and selection

    /// The sequences of the plugin's graph, in order.
    fn ara_graph_sequences(s: &Session) -> Vec<SequenceId> {
        s.doc
            .as_ref()
            .map(|d| d.graph().sequences.keys().copied().collect())
            .unwrap_or_default()
    }

    /// Tells the editor renderer the sequences of the plugin's graph, when they changed.
    fn ara_editor_scope(&mut self, plugin: &PluginRef, s: &mut Session) {
        let want = Self::ara_graph_sequences(s);
        self.ara_editor_set_scope(plugin, s, want);
    }

    fn ara_editor_set_scope(&mut self, plugin: &PluginRef, s: &mut Session, want: Vec<SequenceId>) {
        if s.editor.scope.as_ref() == Some(&want) {
            return;
        }
        let (Slot::Ready(inst), Some(doc)) = (&s.editor.slot, s.doc.as_ref()) else {
            return;
        };
        let handles: Vec<_> = want
            .iter()
            .filter_map(|q| doc.sequence_handle(*q))
            .collect();
        match self
            .plugins
            .host
            .manager()
            .ara_set_editor_scope(inst.id, &handles)
        {
            Ok(()) => {
                s.stats.scopes += 1;
                s.editor.scope = Some(want);
            }
            Err(e) => {
                self.plugins.log(format!(
                    "ARA [{}] the editor's scope was refused: {e}",
                    plugin.id
                ));
                // Not asked again until something changes.
                s.editor.scope = Some(want);
            }
        }
    }

    /// The arrangement's selection as the plugin's: the regions and sequences `exists` lets
    /// through, the focused one first.
    fn ara_selection_of(
        &self,
        s: &Session,
        region_ok: &dyn Fn(RegionId) -> bool,
        sequence_ok: &dyn Fn(SequenceId) -> bool,
    ) -> Option<AraSelection> {
        let doc = s.doc.as_ref()?;
        let d = self.doc();
        let mut regions = Vec::new();
        for clip in self.arrangement.selected_clips() {
            let id = RegionId(clip.0);
            if region_ok(id)
                && let Some(handle) = doc.region_handle(id)
            {
                regions.push(handle);
            }
        }
        let mut sequences = Vec::new();
        let push_track = |device: &DeviceKey, sequences: &mut Vec<_>| {
            let id = graph::sequence_id(device);
            if sequence_ok(id)
                && let Some(handle) = doc.sequence_handle(id)
                && !sequences.contains(&handle)
            {
                sequences.push(handle);
            }
        };
        // The track the selection is about first, then the others.
        let mut tracks = self.arrangement.selected_tracks();
        if let Some(first) = self.arrangement.selected_track()
            && let Some(at) = tracks.iter().position(|t| t == first)
        {
            tracks.swap(0, at);
        }
        for device in &tracks {
            push_track(device, &mut sequences);
        }
        let mut range = None;
        if let Some((lanes, start, end)) = self.arrangement.lane_ranges() {
            for (device, _) in &lanes {
                push_track(device, &mut sequences);
            }
            let rate = d.sample_rate;
            let clock = d.song.frame_clock(rate);
            let (from, to) = (clock.at(start.max(0)), clock.at(end.max(0)));
            if to > from {
                let r = f64::from(rate);
                range = Some((from as f64 / r, (to - from) as f64 / r));
            }
        }
        Some(AraSelection {
            regions,
            sequences,
            range,
        })
    }

    /// Sends the arrangement's selection to the editor view when it changed: once the editor is
    /// open, and then at most once per frame.
    fn ara_editor_selection(&mut self, plugin: &PluginRef, s: &mut Session) {
        if s.editor.selection_frame == Some(self.ara.frame) {
            return;
        }
        let Some(graph) = s.doc.as_ref().map(|d| d.graph().clone()) else {
            return;
        };
        let wanted = self.ara_selection_of(s, &|r| graph.regions.contains_key(&r), &|q| {
            graph.sequences.contains_key(&q)
        });
        let Some(wanted) = wanted else { return };
        if s.editor.selection.as_ref() == Some(&wanted) {
            return;
        }
        self.ara_editor_send_selection(plugin, s, wanted);
        s.editor.selection_frame = Some(self.ara.frame);
    }

    fn ara_editor_send_selection(
        &mut self,
        plugin: &PluginRef,
        s: &mut Session,
        selection: AraSelection,
    ) {
        let Slot::Ready(inst) = &s.editor.slot else {
            return;
        };
        match self.plugins.host.manager().ara_select(inst.id, &selection) {
            Ok(()) => s.stats.selections += 1,
            Err(e) => self.plugins.log(format!(
                "ARA [{}] the editor's selection was refused: {e}",
                plugin.id
            )),
        }
        s.editor.selection = Some(selection);
    }

    /// Before an edit cycle that takes `desired` for the plugin's graph: what the editor holds
    /// of objects the cycle destroys is let go of first (the sequences of the editor renderer,
    /// the regions and sequences of the selection).
    pub(super) fn ara_editor_before_apply(
        &mut self,
        plugin: &PluginRef,
        s: &mut Session,
        desired: &GraphSpec,
    ) {
        if !matches!(s.editor.slot, Slot::Ready(_)) {
            return;
        }
        if let Some(held) = s.editor.scope.clone() {
            let keep: Vec<SequenceId> = held
                .into_iter()
                .filter(|q| desired.sequences.contains_key(q))
                .collect();
            self.ara_editor_set_scope(plugin, s, keep);
        }
        if s.editor.selection.is_some() {
            let Some(graph) = s.doc.as_ref().map(|d| d.graph().clone()) else {
                return;
            };
            let kept = self.ara_selection_of(
                s,
                &|r| graph.regions.contains_key(&r) && desired.regions.contains_key(&r),
                &|q| graph.sequences.contains_key(&q) && desired.sequences.contains_key(&q),
            );
            if let Some(kept) = kept
                && s.editor.selection.as_ref() != Some(&kept)
            {
                self.ara_editor_send_selection(plugin, s, kept);
            }
        }
    }

    // ------------------------------------------------------------------ transport and sound

    /// The song as the monitor needs it now.
    fn ara_published(&mut self, s: &mut Session) -> Published {
        let revision = self.document.revision();
        if s.editor.tempo.as_ref().is_none_or(|(r, _)| *r != revision) {
            let tempo: Tempo = Arc::new(graph::SongTempo::of(self.doc()));
            s.editor.tempo = Some((revision, tempo));
        }
        let tempo = s
            .editor
            .tempo
            .as_ref()
            .map(|(_, t)| Arc::clone(t))
            .expect("the tempo map was just made");
        let d = self.doc();
        let rate = d.sample_rate;
        let playing = self.is_playing();
        let song_frame = if playing {
            i64::try_from(self.sink.transport_state().song_frame).unwrap_or(0)
        } else {
            i64::try_from(d.song.frame_clock(rate).at(self.position().max(0))).unwrap_or(0)
        };
        let loop_range = d.song.loop_enabled.then(|| {
            (
                d.song.loop_range.0 as f64 / PPQ as f64,
                d.song.loop_range.1 as f64 / PPQ as f64,
            )
        });
        Published {
            playing,
            song_frame,
            loop_range,
            tempo,
            rate,
        }
    }

    /// Tells the monitor where the song is.
    fn ara_editor_transport(&mut self, s: &mut Session) {
        let published = self.ara_published(s);
        if let Slot::Ready(Inst {
            monitor: Some(m), ..
        }) = &s.editor.slot
        {
            m.publish(published);
        }
    }

    /// Hands the preview voice to the monitor when it makes sound and nobody else has the voice,
    /// and takes note of a stream that has ended.
    fn ara_editor_voice(&mut self, s: &mut Session) {
        let playing = self.is_playing();
        let free = !self.sink.preview_active();
        let rate = self.doc().sample_rate;
        let Slot::Ready(inst) = &mut s.editor.slot else {
            return;
        };
        let Some(monitor) = inst.monitor.as_ref() else {
            return;
        };
        if let Some(voice) = &inst.voice
            && (voice.is_abandoned() || voice.is_done())
        {
            inst.voice = None;
            monitor.detach();
        }
        if inst.voice.is_some() || playing || !monitor.sounding() || !free {
            return;
        }
        let (mut feed, stream) = preview_channel();
        feed.set_source_rate(rate);
        let voice = stream.monitor();
        if self.sink.preview_start(stream, 1.0).is_ok() {
            monitor.attach(feed);
            inst.voice = Some(voice);
            s.stats.voices += 1;
        }
    }

    /// Takes a request of the plugin for the transport: carried out after the sessions are
    /// polled (see [`Self::ara_run_requests`]).
    pub(super) fn ara_queue_request(&mut self, request: PlaybackRequest) {
        self.ara.requests.push(request);
    }

    /// Carries out the plugin's requests for the transport, in order, unless the setting says
    /// the plugins may not.
    pub(super) fn ara_run_requests(&mut self) {
        if self.ara.requests.is_empty() {
            return;
        }
        let requests = std::mem::take(&mut self.ara.requests);
        let allowed = self.ara_transport_enabled();
        let rate = f64::from(self.doc().sample_rate);
        for request in requests {
            if !allowed {
                self.ara.transport_refused += 1;
                continue;
            }
            self.ara.transport_moves += 1;
            let tick_at = |core: &Self, seconds: f64| -> i64 {
                let frame = (seconds.max(0.0) * rate).round() as u64;
                core.doc()
                    .song
                    .frame_clock(core.doc().sample_rate)
                    .tick_at(frame)
            };
            match request {
                PlaybackRequest::Start => {
                    if !self.is_playing() {
                        self.transport_action(TransportAction::Play);
                    }
                }
                PlaybackRequest::Stop => {
                    if self.is_playing() {
                        self.transport_action(TransportAction::Stop);
                    }
                }
                PlaybackRequest::SetPosition(seconds) => {
                    let tick = tick_at(self, seconds);
                    self.transport_action(TransportAction::Locate(tick));
                }
                PlaybackRequest::SetCycle { start, duration } => {
                    let (a, b) = (
                        tick_at(self, start),
                        tick_at(self, start + duration.max(0.0)),
                    );
                    if b > a {
                        let enabled = self.doc().song.loop_enabled;
                        let _ =
                            self.apply_command(Command::Song(atomik_model::SongCommand::SetLoop {
                                range: (a, b),
                                enabled,
                            }));
                    }
                }
                PlaybackRequest::EnableCycle(on) => {
                    let range = self.doc().song.loop_range;
                    if self.doc().song.loop_enabled != on {
                        let _ =
                            self.apply_command(Command::Song(atomik_model::SongCommand::SetLoop {
                                range,
                                enabled: on,
                            }));
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------ the end

    /// Ends the session's editor: the window, the thread, the instance. Returns the instance to
    /// wait for (the document cannot close before it is gone).
    pub(super) fn ara_release_editor(&mut self, s: &mut Session) -> Option<InstanceId> {
        if let Some(key) = s.editor.window.take() {
            self.ara_close_window(&key);
            self.ara.editor_keys.remove(&key);
        }
        let lost = s.doc.as_ref().is_some_and(|d| d.is_lost());
        let mut gone = None;
        match std::mem::take(&mut s.editor.slot) {
            Slot::Ready(mut inst) => {
                gone = Some(inst.id);
                if let Some(voice) = inst.voice.take()
                    && !voice.is_abandoned()
                    && !voice.is_done()
                {
                    let _ = self.sink.preview_stop();
                }
                let processor: Option<DetachedProcessor> = inst.monitor.take().and_then(|mut m| {
                    m.ask_stop();
                    let started = jobs::now_wall();
                    let limit = if lost { LEAVE_WAIT_LOST } else { STOP_WAIT };
                    while !m.finished() && started.elapsed() < limit {
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    m.take_processor()
                });
                match processor {
                    // Dropping the audio half ends the instance.
                    Some(p) => drop(p),
                    None => {
                        let _ = self.plugins.host.manager().destroy_detached(inst.id);
                    }
                }
            }
            Slot::Creating(ticket) => self.plugins.host.manager().cancel_create_detached(ticket),
            Slot::None | Slot::Failed(_) => {}
        }
        s.editor = Editor::default();
        gone
    }
}
