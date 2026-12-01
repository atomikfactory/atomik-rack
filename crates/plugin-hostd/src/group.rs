//! A group child: one process that hosts several plugin instances.
//!
//! The child is started with `--group <format> --parent-pid <pid>`. Its stdin and stdout carry
//! slot frames (see `atomik_plugin_ipc::group`): slot 0 is the group, every other slot is one
//! instance. An `Attach` on slot 0 makes the instance: its shared block, its doorbell, **its own
//! audio thread** and its own [`Control`], which then speaks the ordinary control protocol on its
//! slot. One audio thread per instance keeps the real-time rule of the ungrouped child: an
//! instance's batch is served by a thread that serves nothing else, so a slow plugin delays only
//! its own audio, and no lock or queue is shared between instances on the audio path.
//!
//! The main thread is the main thread of every plugin in the group (control channel, timers,
//! editor windows). A crash, an abort or a hang of one plugin ends or stalls the whole process:
//! that is the group's crash domain, and the parent treats every instance of the group alike.
//!
//! **An ARA child** is a group whose first slot-0 message is `AraOpen` (see [`crate::ara`]): it
//! holds the plugin's ARA document and only instances bound to it. The two kinds never mix:
//! `AraOpen` is refused once an ordinary instance was attached, an `Attach` without ARA roles is
//! refused in an ARA child, and one with roles is refused anywhere else.

use crate::ara::{self, AraChild, FolderOpener, Frames, Guard};
use crate::args::{Args, Format};
use crate::audio::AudioThread;
use crate::control::{self, Control, Event, WindowInput};
use crate::editor::WindowSystem;
use atomik_device_sdk::{PluginFormat, PluginRef};
use atomik_plugin_ara::{AraError, LocalAraDocument};
use atomik_plugin_clap::ClapBackend;
use atomik_plugin_host::{AraSelection, AraSequenceRef, PluginBackend, mark_main_thread};
use atomik_plugin_ipc::lifetime::exit_after;
use atomik_plugin_ipc::{
    ChildPort, Doorbell, DoorbellName, FromGroup, GROUP_SLOT, MAX_FRAME_BYTES, MAX_GROUP_INSTANCES,
    SharedBlock, SlotWriter, StateAssembler, Step, ToChild, ToGroup, WireRoles, from_group_frame,
    read_frame_with, read_slot_frame, read_to_group,
};
use atomik_plugin_vst3::Vst3Backend;
use std::collections::BTreeMap;
use std::io::{Cursor, ErrorKind, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};

/// What the first slot-0 message made of the child.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Nothing yet: either message may come.
    Fresh,
    /// A group of ordinary instances.
    Ordinary,
    /// A child that holds an ARA document.
    Ara,
}

/// What happened that the group has to react to.
#[derive(Debug)]
pub enum GroupEvent {
    /// A request for one instance, with its blob.
    Frame {
        /// The instance's slot.
        slot: u32,
        /// The request.
        frame: Box<(ToChild, Option<Vec<u8>>)>,
    },
    /// A message of the group itself (slot 0), with its blob: adds an instance, or a request of
    /// the ARA document.
    Group(Box<(ToGroup, Option<Vec<u8>>)>),
    /// A frame on a slot could not be read: that instance is dropped.
    Broken {
        /// The slot.
        slot: u32,
        /// Why.
        text: String,
    },
    /// Stdin ended: the parent is gone or closed the channel.
    Eof,
    /// Time to poll the plugins and forward their messages.
    Tick,
}

/// Where the helper threads deliver group events.
pub trait PostGroup: Clone + Send + 'static {
    /// Delivers `event`; false when the loop is gone.
    fn post(&self, event: GroupEvent) -> bool;
}

impl PostGroup for mpsc::Sender<GroupEvent> {
    fn post(&self, event: GroupEvent) -> bool {
        self.send(event).is_ok()
    }
}

/// The window systems of the instances: one per slot.
pub trait SlotSystems {
    /// The window system of `slot`.
    fn select(&mut self, slot: u32) -> &mut dyn WindowSystem;
    /// The instance left: its window goes with it.
    fn forget(&mut self, slot: u32);
}

/// The no-display window systems: every window request fails.
pub struct NoSlotWindows(crate::driver::NoWindows);

impl Default for NoSlotWindows {
    fn default() -> Self {
        Self(crate::driver::NoWindows)
    }
}

impl SlotSystems for NoSlotWindows {
    fn select(&mut self, _slot: u32) -> &mut dyn WindowSystem {
        &mut self.0
    }
    fn forget(&mut self, _slot: u32) {}
}

/// The child's stdout, shared by the instances: each frame is written whole under the lock.
#[derive(Clone)]
struct SharedOut(Arc<Mutex<Box<dyn Write + Send>>>);

impl Write for SharedOut {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .flush()
    }
}

/// The main-thread half of a group child.
pub struct GroupHost {
    format: Format,
    parent_pid: u32,
    format_override: Option<String>,
    out: SharedOut,
    // Declaration order is drop order: the instances go first, then what holds the document up
    // for them, then the document itself.
    slots: BTreeMap<u32, Control>,
    guards: BTreeMap<u32, Guard>,
    ara: Option<AraChild>,
    kind: Kind,
}

impl GroupHost {
    /// A group of `format` whose frames go to `out`.
    pub fn new(
        format: Format,
        parent_pid: u32,
        format_override: Option<String>,
        out: Box<dyn Write + Send>,
    ) -> Self {
        Self {
            format,
            parent_pid,
            format_override,
            out: SharedOut(Arc::new(Mutex::new(out))),
            slots: BTreeMap::new(),
            guards: BTreeMap::new(),
            ara: None,
            kind: Kind::Fresh,
        }
    }

    fn say(&mut self, msg: &FromGroup) {
        self.say_with(msg, None);
    }

    fn say_with(&mut self, msg: &FromGroup, blob: Option<&[u8]>) {
        // A frame that is over a bound is not sent (the parent's reader would refuse it); a
        // broken pipe shows as EOF on stdin, which ends the process.
        if let Ok(frame) = from_group_frame(msg, blob) {
            let _ = self.out.write_all(&frame);
            let _ = self.out.flush();
        }
    }

    fn say_all(&mut self, frames: Frames) {
        for (msg, blob) in frames {
            self.say_with(&msg, blob.as_deref());
        }
    }

    /// Reacts to one event; `Some(code)` ends the child with that exit code.
    pub fn on_event(&mut self, event: GroupEvent, systems: &mut dyn SlotSystems) -> Option<u8> {
        match event {
            GroupEvent::Eof => {
                for (slot, control) in &mut self.slots {
                    control.shutdown(systems.select(*slot));
                }
                self.slots.clear();
                self.guards.clear();
                self.ara = None;
                Some(0)
            }
            GroupEvent::Group(message) => {
                self.on_group(message.0, message.1);
                None
            }
            GroupEvent::Broken { slot, text } => {
                eprintln!("atomik-plugin-host: slot {slot} broke its channel: {text}");
                self.detach(slot, systems);
                None
            }
            GroupEvent::Frame { slot, frame } => {
                if let (ToChild::AraSetPlaybackRegions { id, regions }, _) = &*frame {
                    let code = self.set_regions(slot, *id, regions, systems);
                    if code.is_some() {
                        self.detach(slot, systems);
                    }
                    return None;
                }
                if let (ToChild::AraSetEditorScope { id, sequences }, _) = &*frame {
                    let code = self.set_scope(slot, *id, sequences, systems);
                    if code.is_some() {
                        self.detach(slot, systems);
                    }
                    return None;
                }
                if let (
                    ToChild::AraSelect {
                        id,
                        regions,
                        sequences,
                        range,
                    },
                    _,
                ) = &*frame
                {
                    let code = self.select(slot, *id, (regions, sequences, *range), systems);
                    if code.is_some() {
                        self.detach(slot, systems);
                    }
                    return None;
                }
                let control = self.slots.get_mut(&slot)?;
                let code = control.on_event(Event::Frame(frame), systems.select(slot));
                if code.is_some() {
                    self.detach(slot, systems);
                }
                None
            }
            GroupEvent::Tick => {
                let mut gone = Vec::new();
                for (slot, control) in &mut self.slots {
                    if control
                        .on_event(Event::Tick, systems.select(*slot))
                        .is_some()
                    {
                        gone.push(*slot);
                    }
                }
                for slot in gone {
                    self.detach(slot, systems);
                }
                // The plugin's own threads report only from inside `notifyModelUpdates`: the
                // tick is what lets it. Progress is thinned there.
                if let Some(ara) = self.ara.as_mut() {
                    let notes = ara.notes(true);
                    self.say_all(notes);
                }
                None
            }
        }
    }

    /// Reacts to a message of the group itself.
    fn on_group(&mut self, msg: ToGroup, blob: Option<Vec<u8>>) {
        match msg {
            ToGroup::Attach {
                slot,
                plugin_file,
                plugin_id,
                block,
                doorbell,
                ara,
            } => {
                if let Err(text) = self.attach(slot, plugin_file, plugin_id, block, doorbell, ara) {
                    self.say(&FromGroup::AttachFailed { slot, text });
                }
            }
            ToGroup::AraOpen {
                id,
                plugin_file,
                plugin_id,
                name,
                rate,
                folders,
            } => {
                let reply = match self.ara_open(plugin_file, plugin_id, &name, rate, &folders) {
                    Ok(reply) => reply(id),
                    Err(e) => ara::error_frame(id, &e).0,
                };
                self.say(&reply);
            }
            request => {
                let id = match &request {
                    ToGroup::AraApply { id, .. }
                    | ToGroup::AraSetAccess { id, .. }
                    | ToGroup::AraStore { id }
                    | ToGroup::AraRestore { id, .. }
                    | ToGroup::AraBlobPart { id, .. }
                    | ToGroup::AraPreserving { id, .. }
                    | ToGroup::AraRequestAnalysis { id, .. }
                    | ToGroup::AraClose { id } => *id,
                    ToGroup::Attach { .. } | ToGroup::AraOpen { .. } => 0,
                };
                let frames = match self.ara.as_mut() {
                    Some(child) => child.handle(request, blob),
                    None => vec![ara::error_frame(
                        id,
                        &AraError::Invalid("no ARA document is open in this process".into()),
                    )],
                };
                self.say_all(frames);
            }
        }
    }

    /// Opens the ARA document: the first message of an ARA child. Refused once an ordinary
    /// instance was attached, or for the built-in test format.
    #[allow(clippy::type_complexity)]
    // Justification: the answer is built once the document is open, from its numbers.
    fn ara_open(
        &mut self,
        plugin_file: String,
        plugin_id: String,
        name: &str,
        rate: u32,
        folders: &[String],
    ) -> Result<Box<dyn FnOnce(u64) -> FromGroup>, AraError> {
        if self.kind != Kind::Fresh {
            return Err(AraError::Invalid(
                "AraOpen must be the first message of an ARA child and one only".to_string(),
            ));
        }
        let format = match (self.format, self.format_override.as_deref()) {
            (_, Some("null")) | (Format::Null, _) => {
                return Err(AraError::Refused(
                    "an ARA child hosts a VST3 or a CLAP plugin".to_string(),
                ));
            }
            (Format::Vst3, _) => PluginFormat::Vst3,
            (Format::Clap, _) => PluginFormat::Clap,
        };
        ara::check_open(&plugin_file, &plugin_id, name, folders).map_err(AraError::Invalid)?;
        let file = PathBuf::from(&plugin_file);
        let plugin = PluginRef {
            format,
            id: plugin_id.clone(),
        };
        let handle = match format {
            PluginFormat::Vst3 => {
                let backend = Vst3Backend::new();
                backend.register_plugin_file(&plugin_id, &file);
                backend.open_ara_factory(&plugin)
            }
            PluginFormat::Clap => {
                let backend = ClapBackend::new();
                backend.register_plugin_file(&plugin_id, &file);
                backend.open_ara_factory(&plugin)
            }
        }
        .map_err(|e| AraError::Refused(e.to_string()))?;
        let folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
        let doc =
            LocalAraDocument::open(handle, name, rate, Arc::new(FolderOpener::new(&folders)))?;
        let child = AraChild::new(doc);
        let (info, generation) = (child.info().clone(), child.generation());
        self.ara = Some(child);
        self.kind = Kind::Ara;
        Ok(Box::new(move |id| FromGroup::AraOpened {
            id,
            info,
            generation,
        }))
    }

    /// Answers `AraSetPlaybackRegions` of the instance in `slot`: the parent's region ids become
    /// the plugin's own handles.
    fn set_regions(
        &mut self,
        slot: u32,
        id: u64,
        regions: &[u64],
        systems: &mut dyn SlotSystems,
    ) -> Option<u8> {
        let handles = match self.ara.as_ref() {
            None => Err("the child holds no ARA document".to_string()),
            Some(_) if regions.len() > atomik_plugin_ipc::ara::MAX_ARA_OPS => Err(format!(
                "{} regions, over the limit of {}",
                regions.len(),
                atomik_plugin_ipc::ara::MAX_ARA_OPS
            )),
            Some(child) => regions
                .iter()
                .map(|r| {
                    child
                        .region_handle(*r)
                        .ok_or_else(|| format!("region {r} is not in the document"))
                })
                .collect(),
        };
        let control = self.slots.get_mut(&slot)?;
        control.set_playback_regions(id, handles, systems.select(slot))
    }

    /// The plugin's handles of the parent's sequence ids, or why one is not in the document.
    fn sequence_handles(&self, sequences: &[u64]) -> Result<Vec<AraSequenceRef>, String> {
        let Some(child) = self.ara.as_ref() else {
            return Err("the child holds no ARA document".to_string());
        };
        if sequences.len() > atomik_plugin_ipc::ara::MAX_ARA_OPS {
            return Err(format!(
                "{} sequences, over the limit of {}",
                sequences.len(),
                atomik_plugin_ipc::ara::MAX_ARA_OPS
            ));
        }
        sequences
            .iter()
            .map(|s| {
                child
                    .sequence_handle(*s)
                    .ok_or_else(|| format!("sequence {s} is not in the document"))
            })
            .collect()
    }

    /// Answers `AraSetEditorScope` of the instance in `slot`: the parent's sequence ids become
    /// the plugin's own handles.
    fn set_scope(
        &mut self,
        slot: u32,
        id: u64,
        sequences: &[u64],
        systems: &mut dyn SlotSystems,
    ) -> Option<u8> {
        let handles = self.sequence_handles(sequences);
        let control = self.slots.get_mut(&slot)?;
        control.set_editor_scope(id, handles, systems.select(slot))
    }

    /// Answers `AraSelect` of the instance in `slot`: the parent's ids become the plugin's own
    /// handles.
    fn select(
        &mut self,
        slot: u32,
        id: u64,
        (regions, sequences, range): (&[u64], &[u64], Option<(f64, f64)>),
        systems: &mut dyn SlotSystems,
    ) -> Option<u8> {
        let selection = self.sequence_handles(sequences).and_then(|sequences| {
            if regions.len() > atomik_plugin_ipc::ara::MAX_ARA_OPS {
                return Err(format!(
                    "{} regions, over the limit of {}",
                    regions.len(),
                    atomik_plugin_ipc::ara::MAX_ARA_OPS
                ));
            }
            let child = self.ara.as_ref().ok_or("the child holds no ARA document")?;
            let regions = regions
                .iter()
                .map(|r| {
                    child
                        .region_handle(*r)
                        .ok_or_else(|| format!("region {r} is not in the document"))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(AraSelection {
                regions,
                sequences,
                range,
            })
        });
        let control = self.slots.get_mut(&slot)?;
        control.select(id, selection, systems.select(slot))
    }

    /// Reacts to what the user did to the editor window of `slot`.
    pub fn on_window(
        &mut self,
        slot: u32,
        input: WindowInput,
        systems: &mut dyn SlotSystems,
    ) -> Option<u8> {
        let control = self.slots.get_mut(&slot)?;
        if control.on_window(input, systems.select(slot)).is_some() {
            self.detach(slot, systems);
        }
        None
    }

    /// Makes the instance of `slot`: block, doorbell, audio thread, control; then it greets. In
    /// an ARA child the instance is bound to the document with `roles` when it is created.
    fn attach(
        &mut self,
        slot: u32,
        plugin_file: String,
        plugin_id: String,
        block: String,
        doorbell: String,
        roles: Option<WireRoles>,
    ) -> Result<(), String> {
        match (self.kind, roles) {
            (Kind::Ara, None) => {
                return Err("an ARA child takes only instances bound to its document".to_string());
            }
            (Kind::Fresh | Kind::Ordinary, Some(_)) => {
                return Err("this child holds no ARA document to bind an instance to".to_string());
            }
            _ => {}
        }
        if slot == GROUP_SLOT || self.slots.contains_key(&slot) {
            return Err(format!("slot {slot} cannot be attached"));
        }
        if self.slots.len() >= MAX_GROUP_INSTANCES {
            return Err(format!(
                "a group holds at most {MAX_GROUP_INSTANCES} instances"
            ));
        }
        let binding = match (roles, self.ara.as_ref()) {
            (Some(roles), Some(child)) => Some(child.binding(roles)?),
            _ => None,
        };
        let block_path = PathBuf::from(block);
        let shared = SharedBlock::open(&block_path)
            .map_err(|e| format!("cannot open the plugin block {}: {e}", block_path.display()))?;
        let bell = Doorbell::open(&DoorbellName(doorbell.clone()), &shared)
            .map_err(|e| format!("cannot open the doorbell {doorbell}: {e}"))?;
        let audio = AudioThread::spawn(ChildPort::new(shared, bell))
            .map_err(|e| format!("cannot start the audio thread: {e}"))?;
        let args = crate::args::with_format_override(
            Args {
                format: self.format,
                plugin_file: PathBuf::from(plugin_file),
                plugin_id,
                block: block_path,
                doorbell,
                parent_pid: self.parent_pid,
            },
            self.format_override.as_deref(),
        );
        let backend = control::make_backend(&args);
        let writer = SlotWriter::new(slot, self.out.clone());
        let mut control = Control::new(&args, backend, audio, Box::new(writer));
        if let Some(binding) = binding {
            control.bind_ara(binding);
        }
        if !control.greet() {
            return Err("the control channel is closed".to_string());
        }
        if self.kind == Kind::Fresh {
            self.kind = Kind::Ordinary;
        }
        // The document refuses to be destroyed while the guard is held: the guard goes after
        // the instance (see `detach`).
        if let Some(child) = self.ara.as_mut() {
            self.guards.insert(slot, child.guard());
        }
        self.slots.insert(slot, control);
        Ok(())
    }

    /// Ends the instance of `slot` and tells the parent.
    fn detach(&mut self, slot: u32, systems: &mut dyn SlotSystems) {
        if let Some(mut control) = self.slots.remove(&slot) {
            control.shutdown(systems.select(slot));
            drop(control);
            // The instance is gone: its hold on the document ends with it.
            self.guards.remove(&slot);
            systems.forget(slot);
            self.say(&FromGroup::Detached { slot });
        }
    }
}

/// Reads slot frames from stdin until it ends, then posts `Eof`.
pub fn spawn_reader<P: PostGroup>(post: P) {
    let started = std::thread::Builder::new()
        .name("host-stdin".to_string())
        .spawn(move || {
            let mut stdin = std::io::stdin().lock();
            let mut assemblers: BTreeMap<u32, StateAssembler> = BTreeMap::new();
            loop {
                let (slot, inner) = match read_slot_frame(&mut stdin) {
                    Ok(frame) => frame,
                    Err(e) => {
                        if e.kind() != ErrorKind::UnexpectedEof {
                            eprintln!("atomik-plugin-host: the control channel broke: {e}");
                        }
                        post.post(GroupEvent::Eof);
                        // As the ungrouped child: when the main thread is stuck inside a plugin
                        // call it cannot end the process, and this does.
                        exit_after(crate::driver::EOF_GRACE);
                        return;
                    }
                };
                let event = if slot == GROUP_SLOT {
                    match read_to_group(inner) {
                        Ok(message) => GroupEvent::Group(Box::new(message)),
                        Err(e) => {
                            eprintln!("atomik-plugin-host: a group message is unreadable: {e}");
                            continue;
                        }
                    }
                } else {
                    // One assembler per slot: each instance has its own state streams.
                    let assembler = assemblers.entry(slot).or_default();
                    match read_frame_with::<ToChild>(
                        &mut Cursor::new(inner),
                        MAX_FRAME_BYTES,
                        ToChild::blob_limit,
                    ) {
                        Ok((msg, blob)) => match assembler.push(msg, blob) {
                            Step::Message(msg, blob) => GroupEvent::Frame {
                                slot,
                                frame: Box::new((msg, blob)),
                            },
                            Step::Pending | Step::Ignored => continue,
                            Step::Refused { id, why } => {
                                eprintln!("atomik-plugin-host: a state stream was refused: {why}");
                                GroupEvent::Frame {
                                    slot,
                                    frame: Box::new((ToChild::RestoreState { id }, None)),
                                }
                            }
                        },
                        Err(e) => GroupEvent::Broken {
                            slot,
                            text: e.to_string(),
                        },
                    }
                };
                if !post.post(event) {
                    return;
                }
            }
        });
    if let Err(e) = started {
        eprintln!("atomik-plugin-host: cannot start the stdin thread: {e}");
    }
}

/// Posts a tick every [`crate::driver::tick_interval`], never more than one that has not been handled.
pub fn spawn_ticker<P: PostGroup>(post: P, pending: Arc<std::sync::atomic::AtomicBool>) {
    use std::sync::atomic::Ordering;
    let started = std::thread::Builder::new()
        .name("host-ticker".to_string())
        .spawn(move || {
            loop {
                crate::driver::tick_pause();
                if !pending.swap(true, Ordering::AcqRel) && !post.post(GroupEvent::Tick) {
                    return;
                }
            }
        });
    if let Err(e) = started {
        eprintln!("atomik-plugin-host: cannot start the ticker thread: {e}");
    }
}

/// Runs the plain loop: no windows. Returns the exit code.
pub fn run_plain(mut host: GroupHost) -> u8 {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (tx, rx) = mpsc::channel();
    let pending = Arc::new(AtomicBool::new(false));
    spawn_reader(tx.clone());
    spawn_ticker(tx, Arc::clone(&pending));
    let mut systems = NoSlotWindows::default();
    while let Ok(event) = rx.recv() {
        if matches!(event, GroupEvent::Tick) {
            pending.store(false, Ordering::Release);
        }
        if let Some(code) = host.on_event(event, &mut systems) {
            return code;
        }
    }
    0
}

/// Runs the group child: the winit loop when the system has a display, the plain loop otherwise.
pub fn run(host: GroupHost) -> u8 {
    mark_main_thread();
    match crate::winit_driver::run_group(host) {
        Ok(code) => code,
        Err(host) => run_plain(*host),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_plugin_ipc::ara::WireAraErrorKind;
    use atomik_plugin_ipc::read_from_group;

    /// What the group wrote, shared with the test.
    #[derive(Clone, Default)]
    struct Wire(Arc<Mutex<Vec<u8>>>);

    impl Write for Wire {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn host(kind: Kind) -> (GroupHost, Wire) {
        let wire = Wire::default();
        let mut host = GroupHost::new(Format::Vst3, 1, None, Box::new(wire.clone()));
        host.kind = kind;
        (host, wire)
    }

    /// The slot-0 messages written so far.
    fn said(wire: &Wire) -> Vec<FromGroup> {
        let bytes = std::mem::take(&mut *wire.0.lock().unwrap_or_else(PoisonError::into_inner));
        let mut cursor = Cursor::new(bytes);
        let mut out = Vec::new();
        while let Ok((slot, inner)) = read_slot_frame(&mut cursor) {
            assert_eq!(slot, GROUP_SLOT);
            out.push(read_from_group(inner).expect("a group message").0);
        }
        out
    }

    fn open(id: u64) -> ToGroup {
        ToGroup::AraOpen {
            id,
            plugin_file: "p.vst3".into(),
            plugin_id: "abc".into(),
            name: "Song".into(),
            rate: 48_000,
            folders: Vec::new(),
        }
    }

    fn attach(ara: Option<WireRoles>) -> ToGroup {
        ToGroup::Attach {
            slot: 1,
            plugin_file: "p.vst3".into(),
            plugin_id: "abc".into(),
            block: "no-such-block".into(),
            doorbell: "no-such-bell".into(),
            ara,
        }
    }

    fn roles() -> WireRoles {
        WireRoles {
            known: 7,
            assigned: 1,
        }
    }

    #[test]
    fn an_ordinary_group_refuses_ara_open_and_stays_ordinary() {
        let (mut h, wire) = host(Kind::Ordinary);
        h.on_group(open(1), None);
        match &said(&wire)[..] {
            [
                FromGroup::AraErr {
                    id: 1, kind, text, ..
                },
            ] => {
                assert_eq!(*kind, WireAraErrorKind::Invalid);
                assert!(text.contains("first message"), "{text}");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(h.kind, Kind::Ordinary);
        assert!(h.ara.is_none());
    }

    #[test]
    fn an_ara_child_refuses_an_instance_without_roles_and_a_second_open() {
        let (mut h, wire) = host(Kind::Ara);
        h.on_group(attach(None), None);
        match &said(&wire)[..] {
            [FromGroup::AttachFailed { slot: 1, text }] => {
                assert!(text.contains("bound to its document"), "{text}");
            }
            other => panic!("{other:?}"),
        }
        h.on_group(open(2), None);
        match &said(&wire)[..] {
            [FromGroup::AraErr { id: 2, kind, .. }] => {
                assert_eq!(*kind, WireAraErrorKind::Invalid);
            }
            other => panic!("{other:?}"),
        }
        assert!(h.slots.is_empty());
    }

    #[test]
    fn a_child_with_no_document_refuses_an_instance_with_roles() {
        for kind in [Kind::Fresh, Kind::Ordinary] {
            let (mut h, wire) = host(kind);
            h.on_group(attach(Some(roles())), None);
            match &said(&wire)[..] {
                [FromGroup::AttachFailed { slot: 1, text }] => {
                    assert!(text.contains("no ARA document"), "{text}");
                }
                other => panic!("{other:?}"),
            }
            assert_eq!(h.kind, kind, "a refusal changes nothing");
        }
    }

    #[test]
    fn a_request_before_the_document_is_open_is_refused_with_its_id() {
        let (mut h, wire) = host(Kind::Fresh);
        for (request, id) in [
            (
                ToGroup::AraApply {
                    id: 5,
                    ops: Vec::new(),
                },
                5,
            ),
            (ToGroup::AraStore { id: 6 }, 6),
            (ToGroup::AraClose { id: 7 }, 7),
        ] {
            h.on_group(request, None);
            match &said(&wire)[..] {
                [FromGroup::AraErr { id: got, kind, .. }] => {
                    assert_eq!(*got, id);
                    assert_eq!(*kind, WireAraErrorKind::Invalid);
                }
                other => panic!("{other:?}"),
            }
        }
    }

    #[test]
    fn a_child_of_the_built_in_test_format_refuses_to_open_a_document() {
        let wire = Wire::default();
        let mut h = GroupHost::new(Format::Null, 1, None, Box::new(wire.clone()));
        h.on_group(open(1), None);
        match &said(&wire)[..] {
            [FromGroup::AraErr { kind, .. }] => assert_eq!(*kind, WireAraErrorKind::Refused),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            h.kind,
            Kind::Fresh,
            "a failed open leaves the child as it was"
        );
    }

    #[test]
    fn a_document_whose_plugin_is_unknown_fails_to_open_and_the_child_lives() {
        mark_main_thread();
        let (mut h, wire) = host(Kind::Fresh);
        h.on_group(open(1), None);
        match &said(&wire)[..] {
            [FromGroup::AraErr { id: 1, kind, .. }] => {
                assert_eq!(*kind, WireAraErrorKind::Refused);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(h.kind, Kind::Fresh);
    }

    #[test]
    fn the_arguments_of_an_open_are_held_to_the_bounds() {
        let long = "x".repeat(atomik_plugin_ipc::ara::MAX_ARA_TEXT + 1);
        assert!(ara::check_open("p", &long, "n", &[]).is_err());
        assert!(ara::check_open("p", "i", &long, &[]).is_err());
        let many = vec!["f".to_string(); atomik_plugin_ipc::ara::MAX_ARA_FOLDERS + 1];
        assert!(ara::check_open("p", "i", "n", &many).is_err());
        assert!(ara::check_open("p", "i", "n", &["f".to_string()]).is_ok());
    }

    #[test]
    fn the_folder_opener_refuses_a_path_outside_its_folders() {
        use atomik_audio_file::{AudioData, write_wav_f32};
        use atomik_plugin_ara::{SourceOpener, SourceSpec};
        let root = std::env::temp_dir().join(format!("atomik-hostd-ara-{}", std::process::id()));
        let inside = root.join("inside");
        let outside = root.join("outside");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let audio = AudioData::new(48_000, vec![vec![0.25; 100], vec![0.5; 100]]).unwrap();
        for dir in [&inside, &outside] {
            write_wav_f32(&dir.join("a.wav"), &audio).unwrap();
        }
        let spec = |path: PathBuf, channels: u16| SourceSpec {
            persistent: "s".into(),
            name: "s".into(),
            path,
            frames: 100,
            rate: 48_000,
            channels,
            dormant: false,
        };
        let opener = ara::FolderOpener::new(std::slice::from_ref(&inside));
        // Inside: read exactly.
        let mut r = opener.open(&spec(inside.join("a.wav"), 2)).expect("opens");
        let (mut l, mut rr) = (vec![0.0f32; 4], vec![0.0f32; 4]);
        r.read(10, &mut [&mut l[..], &mut rr[..]]).expect("reads");
        assert_eq!((l, rr), (vec![0.25; 4], vec![0.5; 4]));
        // Outside, through a `..`, and a file that does not exist: refused.
        for path in [
            outside.join("a.wav"),
            inside.join("..").join("outside").join("a.wav"),
            inside.join("missing.wav"),
        ] {
            assert!(opener.open(&spec(path.clone(), 2)).is_err(), "{path:?}");
        }
        // A file whose channels are not the source's.
        assert!(opener.open(&spec(inside.join("a.wav"), 1)).is_err());
        // A folder that does not exist allows nothing.
        let none = ara::FolderOpener::new(&[root.join("nowhere")]);
        assert!(none.open(&spec(inside.join("a.wav"), 2)).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }
}
