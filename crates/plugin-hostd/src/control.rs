//! The control channel of the child: what the main thread does with each request.
//!
//! One [`Control`] owns the plugin instance and writes every frame to the parent. It is driven
//! by events (a frame from the parent, a tick, the end of stdin, a window event) and answers each
//! request in order. Errors become `Err` frames; they never end the child.

use crate::args::{Args, Format};
use crate::audio::{AudioThread, HANDOVER_TIMEOUT, SHUTDOWN_TIMEOUT};
use crate::builtin::BuiltinBackend;
use crate::driver::TickVote;
use crate::editor::{Editor, WindowSystem};
use crate::notify::to_wire;
use atomik_device_sdk::{MAX_PLUGIN_PARAMS, PluginFormat, PluginRef, PluginStateBlob, RunMode};
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::{
    ActivateConfig, AraBinding, AraRegionRef, AraSelection, AraSequenceRef, BackendError,
    HostHandle, InstanceId, InstantiateOptions, ManagerEnd, PluginBackend, PluginInstance,
    PluginMessage, plugin_channel,
};
use atomik_plugin_ipc::{
    FromChild, MAX_PRESETS, MAX_REPLY_JSON_BYTES, MAX_STATE_BYTES, PROTOCOL_VERSION, ToChild,
    WireErrorKind, WireLayout, WireLevel, needs_stream, write_frame_with, write_state_reply,
};
use atomik_plugin_vst3::Vst3Backend;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

/// The exit code for a protocol or setup mismatch.
pub const EXIT_MISMATCH: u8 = 3;

/// What happened that the child has to react to.
#[derive(Debug)]
pub enum Event {
    /// A request from the parent, with its blob.
    Frame(Box<(ToChild, Option<Vec<u8>>)>),
    /// Stdin ended: the parent is gone or closed the channel.
    Eof,
    /// Time to poll the plugin and forward its messages.
    Tick,
}

/// What the user did to the editor window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowInput {
    /// The user closed the window.
    CloseRequested,
    /// The user resized the window; the size is in the plugin's units.
    Resized(u32, u32),
    /// The window moved or changed size: its outer frame on the screen (physical pixels), which
    /// the app docks the Learn strip to.
    Frame {
        /// Left edge.
        x: i32,
        /// Top edge.
        y: i32,
        /// Outer width.
        w: u32,
        /// Outer height.
        h: u32,
    },
}

/// The plugin backend of a command line.
pub fn make_backend(args: &Args) -> Box<dyn PluginBackend> {
    match args.format {
        Format::Null => Box::new(BuiltinBackend),
        Format::Clap => {
            let backend = ClapBackend::new();
            backend.register_plugin_file(&args.plugin_id, &args.plugin_file);
            Box::new(backend)
        }
        Format::Vst3 => {
            let backend = Vst3Backend::new();
            backend.register_plugin_file(&args.plugin_id, &args.plugin_file);
            Box::new(backend)
        }
    }
}

/// The main-thread half of the child.
pub struct Control {
    plugin: PluginRef,
    backend: Box<dyn PluginBackend>,
    /// Where the frames go. The thread that lists presets writes its answer here too, so a
    /// frame is written under the lock.
    out: Arc<Mutex<Box<dyn Write + Send>>>,
    audio: AudioThread,
    greeted: bool,
    instance: Option<Box<dyn PluginInstance>>,
    /// The instance is activated: its processor lives on the audio thread.
    active: bool,
    messages: Option<ManagerEnd>,
    editor: Editor,
    /// What this control wants of the tick rate (see [`TickVote`]).
    tick_vote: TickVote,
    /// `forward` passed something on since the tick began.
    forwarded: bool,
    /// The ARA document the instance is bound to when it is created (an instance of an ARA
    /// child), with the roles it is given.
    ara: Option<AraBinding>,
}

impl Control {
    /// A control that writes frames to `out`.
    pub fn new(
        args: &Args,
        backend: Box<dyn PluginBackend>,
        audio: AudioThread,
        out: Box<dyn Write + Send>,
    ) -> Self {
        Self {
            plugin: PluginRef {
                format: match args.format {
                    Format::Vst3 => PluginFormat::Vst3,
                    Format::Clap | Format::Null => PluginFormat::Clap,
                },
                id: args.plugin_id.clone(),
            },
            backend,
            out: Arc::new(Mutex::new(out)),
            audio,
            greeted: false,
            instance: None,
            active: false,
            messages: None,
            editor: Editor::default(),
            tick_vote: TickVote::new(),
            forwarded: false,
            ara: None,
        }
    }

    /// The instance is bound to an ARA document when `Instantiate` creates it.
    pub fn bind_ara(&mut self, binding: AraBinding) {
        self.ara = Some(binding);
    }

    /// Answers `AraSetPlaybackRegions`: the regions are already the plugin's own handles (the
    /// group maps the parent's ids), or the text says why they are not. The reply follows what
    /// the plugin posted meanwhile, like every reply.
    pub fn set_playback_regions(
        &mut self,
        id: u64,
        regions: Result<Vec<AraRegionRef>, String>,
        windows: &mut dyn WindowSystem,
    ) -> Option<u8> {
        self.tick_vote.set(true);
        let outcome = match (regions, self.instance.as_mut()) {
            (Err(text), _) => Err(failed(&text)),
            (Ok(_), None) => Err(failed(
                "the plugin is not instantiated yet (send Instantiate first)",
            )),
            (Ok(handles), Some(instance)) => instance
                .ara_set_playback_regions(&handles)
                .map(|()| FromChild::Ok { id }),
        };
        let reply = outcome.unwrap_or_else(|e| err(id, &e));
        self.reply(&reply, None, windows)
    }

    /// Answers `AraSetEditorScope`: the sequences are already the plugin's own handles (the
    /// group maps the parent's ids), or the text says why they are not.
    pub fn set_editor_scope(
        &mut self,
        id: u64,
        sequences: Result<Vec<AraSequenceRef>, String>,
        windows: &mut dyn WindowSystem,
    ) -> Option<u8> {
        self.tick_vote.set(true);
        let outcome = match (sequences, self.instance.as_mut()) {
            (Err(text), _) => Err(failed(&text)),
            (Ok(_), None) => Err(failed(
                "the plugin is not instantiated yet (send Instantiate first)",
            )),
            (Ok(handles), Some(instance)) => instance
                .ara_set_editor_scope(&handles)
                .map(|()| FromChild::Ok { id }),
        };
        let reply = outcome.unwrap_or_else(|e| err(id, &e));
        self.reply(&reply, None, windows)
    }

    /// Answers `AraSelect`: the selection is already made of the plugin's own handles, or the
    /// text says why it is not.
    pub fn select(
        &mut self,
        id: u64,
        selection: Result<AraSelection, String>,
        windows: &mut dyn WindowSystem,
    ) -> Option<u8> {
        self.tick_vote.set(true);
        let outcome = match (selection, self.instance.as_mut()) {
            (Err(text), _) => Err(failed(&text)),
            (Ok(_), None) => Err(failed(
                "the plugin is not instantiated yet (send Instantiate first)",
            )),
            (Ok(selection), Some(instance)) => instance
                .ara_select(&selection)
                .map(|()| FromChild::Ok { id }),
        };
        let reply = outcome.unwrap_or_else(|e| err(id, &e));
        self.reply(&reply, None, windows)
    }

    /// Writes the child's Hello. False when the parent is gone.
    pub fn greet(&mut self) -> bool {
        let hello = FromChild::Hello {
            protocol: PROTOCOL_VERSION,
            pid: std::process::id(),
        };
        self.write(&hello, None)
    }

    /// Writes one frame; false when the parent's pipe is gone. A frame that cannot be sent
    /// because it is too large is dropped (the pipe is fine): only [`Self::reply`] has an
    /// answer to put in its place.
    fn write(&self, msg: &FromChild, blob: Option<&[u8]>) -> bool {
        match write_locked(&self.out, msg, blob) {
            Ok(()) => true,
            Err(e) => unsendable(&e),
        }
    }

    /// Lists the presets on a thread of its own when the plugin's format keeps them as files, so
    /// that a plugin whose main thread is busy does not hold the walk up (nor the walk, the
    /// requests that follow): the thread writes the answer itself. False when the plugin has to
    /// be asked on this thread.
    fn list_presets_aside(&mut self, id: u64) -> bool {
        let Some(lister) = self.instance.as_mut().and_then(|i| i.preset_lister()) else {
            return false;
        };
        let out = Arc::clone(&self.out);
        std::thread::Builder::new()
            .name("host-presets".to_string())
            .spawn(move || {
                let reply = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(lister)) {
                    Ok(list) => FromChild::Presets {
                        id,
                        presets: list.into_iter().take(MAX_PRESETS).map(Into::into).collect(),
                    },
                    Err(_) => err(id, &failed("listing the presets failed")),
                };
                // A gone parent is noticed by the main thread. An answer too large to send is
                // replaced by an error: the parent waits for one.
                if write_locked(&out, &reply, None).is_err_and(|e| unsendable(&e)) {
                    write_locked(&out, &err(id, &too_large_answer()), None).ok();
                }
            })
            .is_ok()
    }

    /// Reacts to one event; `Some(code)` ends the child with that exit code.
    pub fn on_event(&mut self, event: Event, windows: &mut dyn WindowSystem) -> Option<u8> {
        match event {
            Event::Eof => {
                self.shutdown(windows);
                Some(0)
            }
            Event::Tick => self.tick(windows),
            Event::Frame(frame) => {
                let (msg, blob) = *frame;
                self.on_frame(msg, blob, windows)
            }
        }
    }

    /// Reacts to what the user did to the editor window.
    pub fn on_window(&mut self, input: WindowInput, windows: &mut dyn WindowSystem) -> Option<u8> {
        let instance = self.instance.as_deref_mut()?;
        match input {
            WindowInput::CloseRequested => {
                if self.editor.close(instance, windows) {
                    return self.notify(&FromChild::GuiClosed, windows);
                }
            }
            // The window of an embedded editor only has the size the app gave it: what the system
            // reports for it is that size (or a passing one while it is made), never a choice.
            WindowInput::Resized(..) if self.editor.is_embedded() => {}
            WindowInput::Resized(w, h) => self.editor.user_resized(instance, windows, w, h),
            WindowInput::Frame { x, y, w, h } => {
                if self.editor.is_open() {
                    return self.notify(&FromChild::GuiFrame { x, y, w, h }, windows);
                }
            }
        }
        None
    }

    /// True while this control wants the fast tick (tests).
    #[cfg(test)]
    fn wants_fast_tick(&self) -> bool {
        self.tick_vote.is_fast()
    }

    /// Polls the plugin and forwards what it posted since the last tick.
    ///
    /// The tick turns slow (see [`crate::driver::TICK_IDLE`]) after a tick in which nothing was
    /// forwarded, when no editor is open; a call from the parent turns it fast again.
    fn tick(&mut self, windows: &mut dyn WindowSystem) -> Option<u8> {
        self.forwarded = false;
        if let Some(instance) = self.instance.as_mut() {
            instance.poll();
        }
        let code = self.forward(windows);
        self.tick_vote.set(self.forwarded || self.editor.is_open());
        code
    }

    /// Writes every notification the plugin has posted so far, in the order it posted them. Done
    /// before each reply and on `Flush`, so what a call made the plugin post reaches the parent
    /// before the answer, and never waits for a timer (HI-2).
    fn forward(&mut self, windows: &mut dyn WindowSystem) -> Option<u8> {
        // A panic of the plugin on the audio thread: the parent logs it with the plugin's name.
        for text in self.audio.take_panic_lines() {
            self.forwarded = true;
            let log = FromChild::Log {
                level: WireLevel::Warning,
                text,
            };
            if let Some(code) = self.notify(&log, windows) {
                return Some(code);
            }
        }
        while let Some(message) = self.messages.as_ref().and_then(ManagerEnd::try_recv) {
            self.forwarded = true;
            if let Some(instance) = self.instance.as_deref_mut() {
                match &message {
                    PluginMessage::GuiResize { w, h } => {
                        self.editor.plugin_resized(instance, windows, *w, *h);
                    }
                    PluginMessage::GuiRequestShow => self.editor.plugin_visible(windows, true),
                    PluginMessage::GuiRequestHide => self.editor.plugin_visible(windows, false),
                    PluginMessage::GuiClosed => {
                        self.editor.close(instance, windows);
                    }
                    _ => {}
                }
            }
            if let Some(wire) = to_wire(message)
                && let Some(code) = self.notify(&wire, windows)
            {
                return Some(code);
            }
        }
        None
    }

    fn notify(&mut self, msg: &FromChild, windows: &mut dyn WindowSystem) -> Option<u8> {
        if self.write(msg, None) {
            None
        } else {
            self.shutdown(windows);
            Some(0)
        }
    }

    fn on_frame(
        &mut self,
        msg: ToChild,
        blob: Option<Vec<u8>>,
        windows: &mut dyn WindowSystem,
    ) -> Option<u8> {
        self.tick_vote.set(true);
        if !self.greeted {
            return match msg {
                ToChild::Hello { protocol } if protocol == PROTOCOL_VERSION => {
                    self.greeted = true;
                    None
                }
                ToChild::Hello { protocol } => {
                    eprintln!(
                        "atomik-plugin-host: the parent speaks protocol {protocol}, this child speaks {PROTOCOL_VERSION}"
                    );
                    Some(EXIT_MISMATCH)
                }
                _ => {
                    eprintln!("atomik-plugin-host: the first message must be Hello");
                    Some(EXIT_MISMATCH)
                }
            };
        }
        match msg {
            ToChild::Hello { .. } => None,
            ToChild::Shutdown => {
                self.shutdown(windows);
                Some(0)
            }
            ToChild::Instantiate { id } => {
                let reply = self.instantiate(id).unwrap_or_else(|e| err(id, &e));
                self.reply(&reply, None, windows)
            }
            ToChild::ListPresets { id } if self.list_presets_aside(id) => None,
            request => {
                let id = request_id(&request);
                let opens_editor = matches!(request, ToChild::OpenGui { .. });
                let (reply, blob) = self
                    .request(request, blob, windows)
                    .unwrap_or_else(|e| (err(id, &e), None));
                let code = self.reply(&reply, blob.as_deref(), windows);
                // The window is shown after the answer: showing a window owned by the parent's
                // window waits for the parent's thread, which waits for this answer.
                if code.is_none() && opens_editor && matches!(reply, FromChild::GuiOpened { .. }) {
                    self.editor.present(windows);
                    // An editor inside the app's window: the app sizes its frame to it.
                    if self.editor.is_embedded() {
                        let (w, h) = self.editor.size();
                        if let Some(code) = self.notify(&FromChild::GuiResize { w, h }, windows) {
                            return Some(code);
                        }
                    }
                    // Where the window is, for the app's Learn strip.
                    if let Some((x, y, w, h)) = windows.frame() {
                        return self.notify(&FromChild::GuiFrame { x, y, w, h }, windows);
                    }
                }
                code
            }
        }
    }

    /// The requests that need an instance: the answer, with a blob when it carries one.
    fn request(
        &mut self,
        msg: ToChild,
        blob: Option<Vec<u8>>,
        windows: &mut dyn WindowSystem,
    ) -> Result<(FromChild, Option<Vec<u8>>), BackendError> {
        let Some(instance) = self.instance.as_mut() else {
            return Err(failed(
                "the plugin is not instantiated yet (send Instantiate first)",
            ));
        };
        let answer = match msg {
            ToChild::Activate {
                id,
                sample_rate,
                frames,
                offline,
            } => {
                if self.active {
                    return Err(failed("the plugin is already active"));
                }
                if !(sample_rate.is_finite() && sample_rate > 0.0) {
                    return Err(failed("the sample rate is not a positive number"));
                }
                let mode = if offline {
                    RunMode::Offline
                } else {
                    RunMode::Realtime
                };
                let processor = instance.activate(&ActivateConfig {
                    sample_rate,
                    frames,
                    mode,
                })?;
                if !self.audio.install(processor) {
                    return Err(failed("the audio thread did not take the processor"));
                }
                self.active = true;
                FromChild::Activated {
                    id,
                    latency: instance.latency_frames(),
                }
            }
            ToChild::Deactivate { id } => {
                if !self.active {
                    return Err(failed("the plugin is not active"));
                }
                let Some(processor) = self.audio.take(HANDOVER_TIMEOUT) else {
                    return Err(failed("the audio thread did not hand the processor back"));
                };
                instance.deactivate(processor);
                self.active = false;
                FromChild::Ok { id }
            }
            ToChild::CaptureState { id } => {
                let state = instance.capture_state()?;
                // Over what the channel carries: said so, and the plugin goes on running. A state
                // that does not fit one frame is sent in chunks by `write_locked`.
                state_fits(state.0.len())?;
                return Ok((FromChild::State { id }, Some(state.0)));
            }
            ToChild::RestoreState { id } => {
                let blob = blob.ok_or_else(|| failed("RestoreState came without a state"))?;
                instance.restore_state(&PluginStateBlob(blob))?;
                FromChild::Ok { id }
            }
            ToChild::ParamText { id, param, plain } => FromChild::Text {
                id,
                text: instance.param_text(param, plain),
            },
            ToChild::LatencyFrames { id } => FromChild::Latency {
                id,
                frames: instance.latency_frames(),
            },
            ToChild::DefaultPins { id } => FromChild::Pins {
                id,
                pins: instance.default_pins(),
            },
            ToChild::ReadParams { id } => FromChild::ParamValues {
                id,
                values: instance
                    .read_params()
                    .into_iter()
                    .take(MAX_PLUGIN_PARAMS)
                    .collect(),
            },
            ToChild::ListPresets { id } => FromChild::Presets {
                id,
                presets: instance
                    .list_presets()
                    .into_iter()
                    .take(MAX_PRESETS)
                    .map(Into::into)
                    .collect(),
            },
            ToChild::LoadPreset { id, preset } => {
                instance.load_preset(&preset)?;
                FromChild::Ok { id }
            }
            ToChild::TakeLayoutChanged { id } => FromChild::LayoutChanged {
                id,
                layout: instance
                    .take_layout_changed()
                    .then(|| WireLayout::from(instance.layout())),
            },
            ToChild::OpenGui {
                id,
                owner,
                scale,
                embed,
            } => {
                let title = instance.layout().name.clone();
                let (w, h) = self.editor.open(
                    instance.as_mut(),
                    windows,
                    &title,
                    owner.map(Into::into),
                    scale,
                    embed,
                )?;
                FromChild::GuiOpened { id, w, h }
            }
            ToChild::ResizeGui { id, w, h } => {
                if !self.editor.is_embedded() {
                    return Err(failed("the editor is not inside the app window"));
                }
                let (w, h) = self.editor.host_resized(instance.as_mut(), windows, w, h);
                FromChild::GuiSized { id, w, h }
            }
            ToChild::Flush { id } => {
                // The same order as the manager's poll in process: the plugin's main-thread
                // work first, then what it posted. The notifications go out before the `Ok`.
                instance.poll();
                FromChild::Ok { id }
            }
            ToChild::CloseGui { id } => {
                self.editor.close(instance.as_mut(), windows);
                FromChild::Ok { id }
            }
            ToChild::Hello { .. }
            | ToChild::Shutdown
            | ToChild::RestoreStateBegin { .. }
            | ToChild::StateChunk { .. }
            | ToChild::Instantiate { .. }
            | ToChild::AraSetPlaybackRegions { .. }
            | ToChild::AraSetEditorScope { .. }
            | ToChild::AraSelect { .. } => {
                return Err(failed("not a request for an instance"));
            }
        };
        Ok((answer, None))
    }

    fn reply(
        &mut self,
        msg: &FromChild,
        blob: Option<&[u8]>,
        windows: &mut dyn WindowSystem,
    ) -> Option<u8> {
        if let Some(code) = self.forward(windows) {
            return Some(code);
        }
        let written = match write_locked(&self.out, msg, blob) {
            Ok(()) => true,
            // The answer is too large for a frame: the parent gets an error in its place, never
            // a dead child.
            Err(e) if unsendable(&e) => match reply_id(msg) {
                Some(id) => write_locked(&self.out, &err(id, &too_large_answer()), None).is_ok(),
                None => true,
            },
            Err(_) => false,
        };
        if written {
            None
        } else {
            self.shutdown(windows);
            Some(0)
        }
    }

    fn instantiate(&mut self, id: u64) -> Result<FromChild, BackendError> {
        if self.instance.is_some() {
            return Err(failed("the plugin is already instantiated"));
        }
        let (_device_end, manager) = plugin_channel(InstanceId(id));
        let host = HostHandle::new(manager.messenger());
        let instance = match self.ara {
            None => self.backend.instantiate(&self.plugin, host)?,
            Some(binding) => self.backend.instantiate_with(
                &self.plugin,
                host,
                InstantiateOptions { ara: Some(binding) },
            )?,
        };
        let reply = FromChild::Instantiated {
            id,
            layout: WireLayout::from(instance.layout()),
            has_gui: instance.has_gui(),
            latency: instance.latency_frames(),
        };
        self.instance = Some(instance);
        self.messages = Some(manager);
        Ok(reply)
    }

    /// Ends the plugin: it is deactivated if it is active and the instance is dropped. When the
    /// audio thread cannot hand the processor back (it is stuck inside the plugin) the instance
    /// is leaked rather than destroyed under a running processor; the process ends right after.
    pub fn shutdown(&mut self, windows: &mut dyn WindowSystem) {
        if let Some(mut instance) = self.instance.take() {
            self.editor.close(instance.as_mut(), windows);
            if self.active {
                self.active = false;
                match self.audio.take(SHUTDOWN_TIMEOUT) {
                    Some(processor) => instance.deactivate(processor),
                    None => {
                        std::mem::forget(instance);
                        self.messages = None;
                        return;
                    }
                }
            }
            drop(instance);
        }
        self.messages = None;
    }
}

/// Writes one frame (or the stream of a state too large for one) to `out` under its lock. The JSON is held to what the parent's reader
/// accepts ([`MAX_REPLY_JSON_BYTES`]) and a blob to one frame; see [`unsendable`].
fn write_locked(
    out: &Mutex<Box<dyn Write + Send>>,
    msg: &FromChild,
    blob: Option<&[u8]>,
) -> io::Result<()> {
    let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
    // A state that does not fit one frame goes as a stream, all of it under the lock: nothing of
    // another thread comes between its chunks.
    if let (FromChild::State { id }, Some(state)) = (msg, blob)
        && needs_stream(state.len())
    {
        return write_state_reply(&mut *out, *id, state, MAX_REPLY_JSON_BYTES);
    }
    write_frame_with(&mut *out, msg, blob, MAX_REPLY_JSON_BYTES)
}

/// True when a write failed because the frame itself cannot be sent (over a limit, or not
/// encodable): nothing was written and the pipe is fine. Any other error means the parent is
/// gone.
fn unsendable(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput
    )
}

/// What a request is answered with when its answer is too large for the channel.
fn too_large_answer() -> BackendError {
    failed("the answer is too large to send over the plugin channel")
}

/// The request an answer belongs to (none for a notification).
fn reply_id(msg: &FromChild) -> Option<u64> {
    match msg {
        FromChild::Ok { id }
        | FromChild::Err { id, .. }
        | FromChild::Instantiated { id, .. }
        | FromChild::Activated { id, .. }
        | FromChild::State { id }
        | FromChild::Text { id, .. }
        | FromChild::Latency { id, .. }
        | FromChild::Pins { id, .. }
        | FromChild::ParamValues { id, .. }
        | FromChild::Presets { id, .. }
        | FromChild::LayoutChanged { id, .. }
        | FromChild::GuiOpened { id, .. }
        | FromChild::GuiSized { id, .. } => Some(*id),
        _ => None,
    }
}

/// Whether a state of `len` bytes can be sent to the parent: the channel carries at most
/// [`MAX_STATE_BYTES`], and says so with [`BackendError::StateTooLarge`] for more.
fn state_fits(len: usize) -> Result<(), BackendError> {
    if len as u64 > MAX_STATE_BYTES {
        return Err(BackendError::StateTooLarge {
            bytes: len as u64,
            limit: MAX_STATE_BYTES,
        });
    }
    Ok(())
}

fn failed(text: &str) -> BackendError {
    BackendError::Failed(text.to_string())
}

fn err(id: u64, e: &BackendError) -> FromChild {
    let (kind, text) = WireErrorKind::of(e);
    FromChild::Err { id, kind, text }
}

/// The id of a request (0 for `Hello` and `Shutdown`, which have none).
fn request_id(msg: &ToChild) -> u64 {
    match msg {
        ToChild::Instantiate { id }
        | ToChild::Activate { id, .. }
        | ToChild::Deactivate { id }
        | ToChild::CaptureState { id }
        | ToChild::RestoreState { id }
        | ToChild::ParamText { id, .. }
        | ToChild::LatencyFrames { id }
        | ToChild::DefaultPins { id }
        | ToChild::ListPresets { id }
        | ToChild::ReadParams { id }
        | ToChild::LoadPreset { id, .. }
        | ToChild::TakeLayoutChanged { id }
        | ToChild::OpenGui { id, .. }
        | ToChild::ResizeGui { id, .. }
        | ToChild::CloseGui { id }
        | ToChild::AraSetPlaybackRegions { id, .. }
        | ToChild::AraSetEditorScope { id, .. }
        | ToChild::AraSelect { id, .. }
        | ToChild::Flush { id } => *id,
        ToChild::Hello { .. }
        | ToChild::Shutdown
        | ToChild::RestoreStateBegin { .. }
        | ToChild::StateChunk { .. } => 0,
    }
}

#[cfg(test)]
mod tests;
