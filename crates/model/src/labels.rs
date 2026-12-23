//! Names for the undo steps: `Command::label` gives the menu text of one command ("Move Device",
//! "Add Clip"), the [`crate::Document`] keeps the name of every step it records and
//! [`crate::Document::undo_label`] / [`crate::Document::redo_label`] hand the next one out. A
//! command without an entry here is called [`DEFAULT_LABEL`]. A step several commands share (a
//! drag that merges, a follow-up joined to the step before) keeps the name of the first.

use crate::{
    Command, ConsoleCommand, ContainerCommand, MetaChange, PluginCommand, SongCommand,
    WorkflowCommand,
};
use std::collections::VecDeque;

/// The name of a step whose command has no entry in the table.
pub const DEFAULT_LABEL: &str = "Edit";

/// The name of the undo step an accepted assistant proposal makes. The app writes the
/// proposal's title after it ("Assistant: Bassline for the drop"); the model only knows the
/// fixed part, so the labels stay static text the interface can translate.
pub const ASSISTANT_LABEL: &str = "Assistant";

/// One step of the history as the history list shows it: its name and a stamp that identifies
/// it. Stamps rise with every step the documents of the process record (a step keeps its stamp
/// through undo and redo, a joined or merged step keeps the first one), so the app can attach
/// the time it saw a step made without the model reading a clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryStep {
    /// The name of the step (`"Move Device"`, `"Add Clip"`).
    pub label: &'static str,
    /// The stamp of the step.
    pub stamp: u64,
}

static STEP_STAMPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl HistoryStep {
    /// A new step called `label`, with the next stamp.
    pub(crate) fn new(label: &'static str) -> Self {
        Self {
            label,
            stamp: STEP_STAMPS.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        }
    }
}

/// The names of the undo, redo and trial steps, in the order of the steps they belong to.
#[derive(Debug, Clone, Default)]
pub(crate) struct Labels {
    pub(crate) undo: VecDeque<HistoryStep>,
    pub(crate) redo: Vec<HistoryStep>,
    pub(crate) trial: Vec<HistoryStep>,
    pub(crate) trial_redo: Vec<HistoryStep>,
}

impl Command {
    /// The undo-menu name of this command, `"Edit"` when it has none of its own. A batch is
    /// named after its first command.
    pub fn label(&self) -> &'static str {
        match self {
            Command::AddDevice { .. } | Command::AddDeviceAt { .. } => "Add Device",
            Command::AddRackColumn => "Add Rack Column",
            Command::RemoveRackColumn { .. } => "Remove Rack Column",
            Command::RemoveDevice { .. } => "Delete Device",
            Command::MoveDevice { .. } => "Move Device",
            Command::SetFolded { .. } => "Fold Device",
            Command::Rename { .. } => "Rename",
            Command::SetColor { .. } => "Set Color",
            Command::SetSkin { .. } => "Set Skin",
            Command::Connect(_) => "Connect Cable",
            Command::Disconnect { .. } => "Disconnect Cable",
            Command::SetParam { .. } => "Change Parameter",
            Command::SetTempo(_) | Command::DragTempo { .. } => "Change Tempo",
            Command::Song(c) => song_label(c),
            Command::RelinkAsset { .. } => "Relink Sample",
            Command::RenameAsset { .. } => "Rename Sample",
            Command::SetInputChannels(_) | Command::SetOutputChannels(_) => "Set Channels",
            Command::SetChannelOff { off: true, .. } => "Switch Channel Off",
            Command::SetChannelOff { off: false, .. } => "Switch Channel On",
            Command::SetSongInfo(_) => "Edit Song Information",
            Command::SetMasterTune(_) => "Change Master Tune",
            Command::SetRackSort(_) => "Sort Rack",
            Command::SetReferences(_) => "Edit Reference Tracks",
            Command::SetDelivery(_) => "Set Delivery Target",
            Command::SetCameraOverride(_) => "Set Camera Settings",
            Command::SetInsertsFolded(_) => "Fold Inserts",
            Command::SetSpectrumCurves(_) => "Set Spectrum Curve",
            Command::Video(c) => crate::video::label(c),
            Command::Ara(c) => crate::ara_cmd::label(c),
            Command::ConvertSampleRate { .. } => "Convert Sample Rate",
            Command::Console(c) => console_label(c),
            Command::Container(c) => container_label(c),
            Command::Plugin(PluginCommand::Add { .. } | PluginCommand::AddAt { .. }) => {
                "Add Plugin"
            }
            Command::Plugin(PluginCommand::Relink { .. }) => "Relink Plugin",
            Command::Plugin(PluginCommand::SetState { .. }) => "Change Plugin Patch",
            Command::Batch(commands) => commands.first().map_or(DEFAULT_LABEL, Command::label),
            Command::SetZones { .. } => "Edit Zones",
            Command::SetPattern { .. } | Command::AddPattern { .. } => "Edit Pattern",
            Command::SetDrumStep { .. }
            | Command::SetDrumStepFx { .. }
            | Command::SetDrumPattern { .. } => "Edit Drum Pattern",
            Command::SetCurves { .. } => "Edit Curves",
            Command::Workflow(c) => workflow_label(c),
            _ => DEFAULT_LABEL,
        }
    }
}

fn song_label(c: &SongCommand) -> &'static str {
    match c {
        SongCommand::AddTrack { .. }
        | SongCommand::AddAudioTrack { .. }
        | SongCommand::AddRenderedTrack { .. } => "Add Track",
        SongCommand::AddStemTracks { .. } => "Separate Stems",
        SongCommand::RemoveTrack { .. } => "Delete Track",
        SongCommand::SetTrackFlags { .. } => "Change Track",
        SongCommand::MoveTrack { .. } => "Move Track",
        SongCommand::MoveTracks { devices, .. } if devices.len() > 1 => "Move Tracks",
        SongCommand::MoveTracks { .. } => "Move Track",
        SongCommand::MoveGroupTo { .. } => "Move Folder",
        SongCommand::SetGroupFlags { .. } => "Change Folder",
        SongCommand::AddAutomationLane { .. } => "Add Automation Lane",
        SongCommand::RemoveAutomationLane { .. } => "Remove Automation Lane",
        SongCommand::AddClip { .. } | SongCommand::AddAudioClip { .. } => "Add Clip",
        SongCommand::RemoveClip { .. } => "Delete Clip",
        SongCommand::SetClipGeometry { .. } => "Move Clip",
        SongCommand::SetClipContent { .. } => "Edit Clip",
        SongCommand::SetClipParamLanes { .. } => "Edit Parameter Lane",
        SongCommand::SetClipMidi { .. } => "Edit Clip MIDI Data",
        SongCommand::SplitClip { .. } => "Split Clip",
        SongCommand::DuplicateClip { .. } => "Duplicate Clip",
        SongCommand::SetClipMeta {
            name: MetaChange::Keep,
            ..
        } => "Colour Clips",
        SongCommand::SetClipMeta { .. } => "Rename Clip",
        SongCommand::SetClipPatternOffset { .. } => "Set Pattern Offset",
        SongCommand::SetTempoMap(_) | SongCommand::DragTempoMap { .. } => "Edit Tempo Map",
        SongCommand::SetSheets(_) => "Edit Chord Sheets",
        SongCommand::SetMarkers(_) | SongCommand::DragMarkers { .. } => "Edit Markers",
        SongCommand::SetHarmony(_) | SongCommand::DragHarmony { .. } => "Edit Key and Chords",
        SongCommand::SetLoop { .. } => "Set Loop",
        SongCommand::SetSongEnd(_) => "Set Song End",
        SongCommand::Launcher(c) => crate::launcher::label(c),
        SongCommand::QuantizeNotes { .. } | SongCommand::ApplyQuantize { .. } => "Quantize",
        SongCommand::SetClipGroove { .. } => "Set Clip Groove",
        SongCommand::SetLaneGroove { groove: None, .. } => "Clear Lane Groove",
        SongCommand::SetLaneGroove { .. } => "Set Lane Groove",
        SongCommand::SetLaneSplit { .. } => "Set Lane Split",
        SongCommand::ApplyNoteTool { tool, .. } => tool.label(),
        SongCommand::MoveNoteLane { copy: true, .. } => "Copy Lane",
        SongCommand::MoveNoteLane { .. } => "Move Lane",
        SongCommand::MergeNoteLanes { .. } => "Merge Lanes",
        SongCommand::FreezeTrack { .. } => "Freeze Track",
        SongCommand::RefreezeTrack { .. } => "Re-render Frozen Track",
        SongCommand::UnfreezeTrack { .. } => "Unfreeze Track",
        _ => DEFAULT_LABEL,
    }
}

fn console_label(c: &ConsoleCommand) -> &'static str {
    match c {
        ConsoleCommand::AddChannel { .. } | ConsoleCommand::AddChannelFor { .. } => "Add Channel",
        ConsoleCommand::AddMixChannel { .. } => "Add Mix Channel",
        ConsoleCommand::CreateParallel { .. } => "Create Parallel Channel",
        ConsoleCommand::SetSendFollow(_) => "Send Follow",
        ConsoleCommand::RemoveChannel { .. } => "Delete Channel",
        ConsoleCommand::MoveChannel { .. } => "Move Channel",
        ConsoleCommand::SetReturn { .. } => "Set Send Effect",
        ConsoleCommand::SetInsert { .. }
        | ConsoleCommand::AddInsert { .. }
        | ConsoleCommand::ExtractInsert { .. }
        | ConsoleCommand::MoveInsert { .. } => "Edit Inserts",
        ConsoleCommand::PasteSettings { .. } => "Paste Channel Settings",
        ConsoleCommand::ResetStrip { .. } => "Reset Channel",
        ConsoleCommand::ClearInserts { .. } => "Clear Inserts",
        ConsoleCommand::CreateBus { .. } => "Create Bus",
        ConsoleCommand::DeleteBus { .. } => "Delete Bus",
        ConsoleCommand::SetOutput { .. } => "Set Output",
        ConsoleCommand::CreateVca { .. } | ConsoleCommand::CreateVcaForFolder { .. } => {
            "Create VCA"
        }
        ConsoleCommand::SetVcaFollow { .. } => "Follow Folder",
        ConsoleCommand::RouteFolderToBus { .. } | ConsoleCommand::RouteFolderToNewBus { .. } => {
            "Route Folder to Bus"
        }
        ConsoleCommand::UnrouteFolder { .. } => "Stop Routing Folder",
        ConsoleCommand::RouteVcaToBus { .. } | ConsoleCommand::RouteVcaToNewBus { .. } => {
            "Route Group to Bus"
        }
        ConsoleCommand::UnrouteVca { .. } => "Stop Routing Group",
        ConsoleCommand::AssignToVca { .. } => "Assign to VCA",
        ConsoleCommand::DeleteVca { .. } => "Delete VCA",
        ConsoleCommand::SetVcaParent { .. } => "Nest Group",
        ConsoleCommand::SetSnapshotEffects { .. } => "Snapshot Effect Parameters",
        ConsoleCommand::SetSnapshotNote { .. } => "Snapshot Note",
        ConsoleCommand::SetSnapshotColor { .. } => "Snapshot Colour",
        ConsoleCommand::MorphSnapshots { .. } | ConsoleCommand::MorphFromMix { .. } => {
            "Morph Snapshots"
        }
        ConsoleCommand::SetSnapshotMarker { .. } => "Snapshot Marker",
        ConsoleCommand::CompareStrip { .. } => "Compare Strip",
        ConsoleCommand::SetLocked { locked: true, .. } => "Lock Channel",
        ConsoleCommand::SetLocked { locked: false, .. } => "Unlock Channel",
        _ => DEFAULT_LABEL,
    }
}

fn container_label(c: &ContainerCommand) -> &'static str {
    match c {
        ContainerCommand::SetOpen { open: true, .. } => "Unfold Container",
        ContainerCommand::SetOpen { open: false, .. } => "Fold Container",
        ContainerCommand::Combine { .. } => "Combine",
        ContainerCommand::Uncombine { .. } => "Uncombine",
        ContainerCommand::MoveIntoContainer { .. } => "Move Into Container",
        ContainerCommand::MoveOutOfContainer { .. } => "Move Out of Container",
        ContainerCommand::DuplicateContainer { .. } => "Duplicate Container",
        ContainerCommand::SetMacroKind { .. } => "Set Macro Type",
        _ => DEFAULT_LABEL,
    }
}

fn workflow_label(c: &WorkflowCommand) -> &'static str {
    match c {
        WorkflowCommand::RemoveDevices { .. } | WorkflowCommand::DeleteDevices { .. } => {
            "Delete Devices"
        }
        WorkflowCommand::DuplicateDevices { .. } => "Duplicate Devices",
        WorkflowCommand::PasteDevices { .. } | WorkflowCommand::PasteDevicesAt { .. } => {
            "Paste Devices"
        }
        WorkflowCommand::MoveDevices { .. } | WorkflowCommand::MoveDevicesToSlot { .. } => {
            "Move Device"
        }
        WorkflowCommand::CreateInstrument { .. } | WorkflowCommand::CreateInstrumentAt { .. } => {
            "Create Instrument"
        }
        WorkflowCommand::CreateEffect { .. } | WorkflowCommand::CreateEffectAt { .. } => {
            "Create Effect"
        }
        WorkflowCommand::CreatePlayer { .. } => "Create Player",
        WorkflowCommand::ReplaceDevice { .. } => "Replace Device",
        WorkflowCommand::ApplyMasterChain { .. } => "Load Master Chain",
        WorkflowCommand::SplitSub { .. } => "Split Sub",
        WorkflowCommand::AddReverbSend { .. } => "Add Reverb Send",
        WorkflowCommand::DuckFrom { .. } => "Duck from Track",
        WorkflowCommand::GentlePump { .. } => "Add Gentle Pump",
        WorkflowCommand::RemoveDucking { .. } => "Remove Ducking",
        WorkflowCommand::AddRumble { .. } => "Add Rumble",
        WorkflowCommand::AddTransition { edit, .. } => match edit {
            crate::transition::TransitionEdit::FilterDown { .. } => "Add Filter Down Transition",
            crate::transition::TransitionEdit::Silence => "Add Silence Transition",
            crate::transition::TransitionEdit::Fill { .. } => "Add Fill Transition",
        },
        WorkflowCommand::SetFoldedMany { .. } => "Fold Devices",
        WorkflowCommand::SortChannels { key, .. } => match key {
            crate::SortKey::Name => "Sort Channels by Name",
            crate::SortKey::Type => "Sort Channels by Type",
            crate::SortKey::TrackOrder => "Sort Channels by Track Order",
        },
        WorkflowCommand::SetModSlot { value, .. } => match value {
            Some(_) => "Set Modulation",
            None => "Clear Modulation",
        },
        WorkflowCommand::AutoRoute { .. } => "Auto-route",
        WorkflowCommand::DisconnectDevice { .. } | WorkflowCommand::DisconnectDevices { .. } => {
            "Disconnect"
        }
        WorkflowCommand::DuplicateTrack { .. } => "Duplicate Track",
        WorkflowCommand::DuplicateTracks { devices, place } => match (devices.len(), place) {
            (1, None) => "Duplicate Track",
            (1, Some(_)) => "Copy Track",
            (_, None) => "Duplicate Tracks",
            (_, Some(_)) => "Copy Tracks",
        },
        WorkflowCommand::PasteClips { .. } => "Paste Clips",
        WorkflowCommand::PasteTakes { .. } => "Paste Takes",
        WorkflowCommand::DuplicateClips { .. } => "Duplicate Clips",
        WorkflowCommand::MoveClips { copy: true, .. } => "Copy Clips",
        WorkflowCommand::MoveClips { .. } => "Move Clips",
        WorkflowCommand::RepeatClips { .. } => "Repeat Clips",
        WorkflowCommand::RemoveClips { .. } => "Delete Clips",
        WorkflowCommand::SplitClips { .. } => "Split Clips",
        WorkflowCommand::JoinClips { .. } | WorkflowCommand::RenderJoin { .. } => "Join Clips",
        WorkflowCommand::AutomationIntoClip { .. } => "Move Automation into Clip",
        WorkflowCommand::ConvertLoop { .. } | WorkflowCommand::RenderLoop { .. } => "Convert Loop",
        WorkflowCommand::ExtractNotes { .. } => "Extract Notes",
        WorkflowCommand::ExplodeNotes { .. } => "Explode Notes",
        WorkflowCommand::DuplicateLoopInstance { .. } => "Make Loop Instance Independent",
        WorkflowCommand::TrimClips { .. } => "Trim Clips",
        WorkflowCommand::ExtendClips { next: true, .. } => "Extend to Next Clip",
        WorkflowCommand::ExtendClips { next: false, .. } => "Extend to Previous Clip",
        WorkflowCommand::ReverseClips { .. } => "Reverse Clips",
        WorkflowCommand::ScaleTempo { .. } => "Scale Tempo",
        WorkflowCommand::StretchClips { .. } => "Stretch Clips",
        WorkflowCommand::MoveCrossfade { .. } => "Move Crossfade",
        WorkflowCommand::ResizeCrossfade { .. } => "Resize Crossfade",
        WorkflowCommand::ChopClips { .. } => "Chop Clips",
        WorkflowCommand::CleanupAutomation { .. } => "Cleanup Automation",
        WorkflowCommand::InsertTime { .. } => "Insert Bars",
        WorkflowCommand::RemoveTime { .. } => "Remove Bars",
        WorkflowCommand::PasteNotes { .. } | WorkflowCommand::DuplicateNotes { .. } => "Edit Notes",
        WorkflowCommand::ApplyPatch { .. } => "Load Patch",
        WorkflowCommand::ResetDevice { .. } => "Reset Device",
        _ => DEFAULT_LABEL,
    }
}
