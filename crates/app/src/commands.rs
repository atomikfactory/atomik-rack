//! App commands and the menu model shared by the in-window menu bar and the native (macOS)
//! menus.
//!
//! Keys are not decided here: every [`AppCommand`] maps to a command id of the registry
//! ([`AppCommand::command_id`]) and the shortcut text of a menu item is derived from the active
//! keymap ([`menus`]); the key router lives in `atomik_ui::keymap` and the shell.

use crate::midi_file::MidiResolution;
use crate::practice::PracticeAction;
use crate::record::InputQuantize;
use crate::settings::ClockLock;
pub use crate::transition_choice::TransitionChoice;
use crate::windows::WindowKind;
use atomik_engine::{ReferenceBand, ReferenceSolo};
use atomik_model::{FadeCurve, SortKey, ThinLevel, WarpMode};
use atomik_ui::arrangement::{AudioMenu, HeightPreset, LaneMenu, OrgMenu};
use atomik_ui::big_meter::MeterMode;
use atomik_ui::keymap::{
    APP_ZOOM_ARGS, ARA_EDIT_ARGS, CLIP_PARAM_MODE_ARGS, EXPORT_FOR_ARGS, INPUT_CHANNEL_ARGS,
    Keymap, MAP_COMMAND_ARGS, MORPH_TIME_ARGS, OUTPUT_CHANNEL_ARGS, PRACTICE_COUNT_IN_ARGS,
    PRACTICE_SPEED_ARGS, RATE_ARGS, RECENT_ARGS, REFERENCE_BAND_ARGS, REFERENCE_CUE_ARGS,
    REFERENCE_SELECT_ARGS, REFERENCE_SOLO_ARGS, SONG_ARGS, TEMPLATE_ARGS,
};
use atomik_ui::{CableVisibility, Flip, ThemeChoice, TrainerValue, TransportAction};
use std::borrow::Cow;

/// Something the user asked the app to do (menu item or shortcut).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    /// File ▸ New.
    New,
    /// File ▸ New at Sample Rate: a new project at this rate in Hz (44100, 48000, 88200, 96000 or 192000).
    NewAtRate(u32),
    /// File ▸ Convert Sample Rate: moves the open project to this rate (resamples its audio, one
    /// undo step).
    ConvertRate(u32),
    /// File ▸ MIDI Export Resolution: the ticks per quarter note of the MIDI files written from
    /// now on (kept in the preferences).
    SetMidiResolution(MidiResolution),
    /// File ▸ Import ▸ Detect Chords from Notes: whether Import MIDI as Song writes the chords
    /// of the notes to the chord lane when the file names none.
    ToggleMidiChords,
    /// Audio ▸ Input Channels: the host inputs the project asks for (0 to 32).
    InputChannels(u16),
    /// Audio ▸ Output Channels: the host outputs the project asks for (1 to 32).
    OutputChannels(u16),
    /// File ▸ Open….
    Open,
    /// File ▸ Open Recent ▸ a song: the song at this place of the recent list (0 is the newest).
    OpenRecent(usize),
    /// File ▸ Open Recent ▸ Clear Menu: forget the recent songs.
    ClearRecent,
    /// File ▸ New from Template ▸ a template: a new untitled song from the template at this
    /// place of the templates folder's list (0 is the first; asks about unsaved changes).
    NewFromTemplate(usize),
    /// File ▸ New from Template ▸ Save as Template: a copy of the song in the templates folder.
    SaveAsTemplate,
    /// File ▸ New from Template ▸ Show Template Folder: opens the folder in the file manager.
    ShowTemplateFolder,
    /// File ▸ New from Template ▸ Use Song as Default Song: File ▸ New opens a copy of this song.
    SetDefaultSong,
    /// File ▸ New from Template ▸ Reset Default Song: File ▸ New opens the starter project again.
    ResetDefaultSong,
    /// File ▸ Song Information…: the title, author, notes, address and e-mail of the song.
    SongInfo,
    /// File ▸ Start Screen…: the box with a new song, the templates and the recent songs.
    StartScreen,
    /// File ▸ Save Version…: keeps the song as it is under a name (the versions panel).
    SaveVersion,
    /// File ▸ Versions…: the versions of the project, with Restore and Protect.
    Versions,
    /// File ▸ Restore from Backup…: the backup copies of the project, to open one as a new song.
    RestoreBackup,
    /// File ▸ Export Project Archive…: the project and its audio as one `.atomikz` file.
    ExportArchive,
    /// File ▸ Share Project…: the project, its audio, a preview, the stems and the credits as one
    /// `.atomikz` file (the share panel).
    ShareProject,
    /// File ▸ Import Project Archive…: unpack an archive beside itself and open the project.
    ImportArchive,
    /// File ▸ Cancel Project Archive: stop the archive that is being written or unpacked.
    CancelArchive,
    /// File ▸ Video ▸ Check FFmpeg: look for the user's FFmpeg and say what was found.
    CheckFfmpeg,
    /// File ▸ Video ▸ Prepare Video…: probe a film and build its proxy (a dialog picks the film).
    PrepareVideo,
    /// File ▸ Video ▸ Cancel Video Job: stop the check or the preparation that runs.
    CancelVideo,
    /// File ▸ Video ▸ Import Video…: probe a film and put it in the song at its start (a dialog
    /// picks the film), then build its proxy in the background.
    ImportVideo,
    /// File ▸ Video ▸ Import Video Audio: take the film's sound out through FFmpeg and put it on a
    /// new track, lined up with the film's first frame (a pop-up asks which track when the film
    /// has several).
    ImportVideoAudio,
    /// File ▸ Video ▸ Import Audio with Video: Import Video imports the film's sound too, off or
    /// on.
    ImportVideoWithAudio,
    /// File ▸ Video ▸ Keep Audio with Video: the film's sound follows the film when it is moved
    /// or trimmed, off or on.
    KeepVideoAudio,
    /// File ▸ Video ▸ Remove Video: take the film out of the song (the file stays).
    RemoveVideo,
    /// File ▸ Video ▸ Relink Video…: point the song's film at another file (a dialog picks it).
    RelinkVideo,
    /// File ▸ Video ▸ Move Video to Playhead: start the film where the playhead is.
    MoveVideoToPlayhead,
    /// File ▸ Video ▸ Trim Video Start to Playhead: cut the film's beginning up to the playhead.
    TrimVideoStart,
    /// File ▸ Video ▸ Trim Video End to Playhead: cut the film's end from the playhead on.
    TrimVideoEnd,
    /// File ▸ Close: end the song and start a new empty one (asks about unsaved changes).
    Close,
    /// File ▸ Save.
    Save,
    /// File ▸ Save As….
    SaveAs,
    /// File ▸ Import Audio…: pick audio files for new tracks or the selected
    /// audio track.
    ImportAudio,
    /// File ▸ Import MIDI…: a MIDI file as one clip on the selected note track, or as new
    /// tracks when none is selected.
    ImportMidi,
    /// File ▸ Import MIDI as Song…: a MIDI file as new tracks from the start, with its tempo map,
    /// meter and markers.
    ImportMidiSong,
    /// File ▸ Import Song from Another DAW…: the arrangement of a Reason 12 to 14 song (instrument and
    /// audio tracks with their clips and recordings, the tempo, meter and loop) as new tracks.
    ImportDawSong,
    /// File ▸ Import Tab or Score File…: a Guitar Pro or MusicXML file as new tracks with their
    /// tab, at the playhead.
    ImportTab,
    /// File ▸ Import Tab or Score as Song…: the same from the start, with the file's tempo map,
    /// meter, markers, chords and key.
    ImportTabSong,
    /// File ▸ Import Chord Sheet…: a chord sheet text file into the song's chord sheets.
    ImportSheet,
    /// File ▸ Sound Analyst…: the panel that measures an audio file and proposes a starting patch
    /// to recreate it.
    SoundAnalyst,
    /// File ▸ Delivery Targets: the panel of the delivery targets, on its Targets page.
    DeliveryTargets,
    /// Edit ▸ Peak Surgeon: the same panel on its Peaks page, for the selected audio clip.
    PeakSurgeon,
    /// File ▸ Relink Missing Audio…: list the project's missing audio files and find them
    /// (a file each, or a folder search). Only enabled while some are missing.
    RelinkAudio,
    /// File ▸ Collect Files…: copy the audio the project uses into its own bundle folder.
    CollectFiles,
    /// File ▸ Preview Collect Files: say what Collect Files would copy, without copying.
    CollectPreview,
    /// File ▸ Cancel Collect or Move: stop the copying of audio that Collect Files, Move Project
    /// or Save As is doing. Only enabled while Collect Files or Move Project runs.
    CancelCollect,
    /// File ▸ Move Project…: the project and its audio go to a folder you pick, and the old
    /// project is removed once the copy is checked.
    MoveProject,
    /// File ▸ Export Patch… (the rack as patch v2, without the song).
    ExportPatch,
    /// File ▸ Export MIDI Clip…: the selected note clip as a MIDI file.
    ExportMidiClip,
    /// File ▸ Export MIDI Track…: the selected note track as a MIDI file.
    ExportMidiTrack,
    /// File ▸ Export MIDI Song…: every note track as a type 1 MIDI file.
    ExportMidiSong,
    /// File ▸ Export Tab as MusicXML…: the selected note clip, or the song, as MusicXML.
    ExportTabMusicXml,
    /// File ▸ Export Tab as Text…: the selected note clip, or the song, as ASCII tab.
    ExportTabText,
    /// File ▸ Export Chord Sheet as Text…: the song's first chord sheet, chords over lyrics.
    ExportSheetText,
    /// File ▸ Export Tab as PDF…: the selected note clip, or the song, as a printable tab.
    ExportTabPdf,
    /// File ▸ Export Chord Sheet as PDF…: the song's chord sheet, printable.
    ExportSheetPdf,
    /// File ▸ Export Song as Audio File…: the song from the start to the End marker, plus its tail.
    ExportSongAudio,
    /// File ▸ Export Loop as Audio File…: exactly the range between the locators.
    ExportLoopAudio,
    /// File ▸ Export Selection as Audio File…: exactly the time range selected on the lanes.
    ExportSelectionAudio,
    /// File ▸ Export Stems as Audio Files…: one file per mixer strip, in a folder.
    ExportStems,
    /// File ▸ Export for ▸ a preset: the export of a purpose (streaming, podcast, video, stems for
    /// mixing, club or a preset of the user's), by place in the list of presets; a dialog asks
    /// for the file (a folder for stems).
    ExportFor(usize),
    /// File ▸ Export ▸ Film with Mix…: the song's film with the mix of the song as its sound.
    ExportFilm,
    /// Help ▸ Export Device Parameter List…: a text table of every built-in device parameter.
    ExportDeviceInfo,
    /// File ▸ Stress Rack: 100 devices, 300 cables.
    StressRack,
    /// File ▸ Stress Song: 8 tracks × 64 bars with automation.
    StressSong,
    /// File ▸ Quit.
    Quit,
    /// Edit ▸ Undo.
    Undo,
    /// Edit ▸ Redo.
    Redo,
    /// Edit ▸ Cut (the focused pane's selection to the clipboard, removed).
    Cut,
    /// Edit ▸ Copy.
    Copy,
    /// Edit ▸ Paste.
    Paste,
    /// Edit ▸ Duplicate.
    Duplicate,
    /// Edit ▸ Delete.
    Delete,
    /// Edit ▸ Select All.
    SelectAll,
    /// Edit ▸ Combine: the selected devices of the rack go into a new container.
    Combine,
    /// Edit ▸ Uncombine: the selected container is dissolved, its devices come back to the rack.
    Uncombine,
    /// Edit ▸ Quantize: quantize the selected notes or clips with the quantize panel's last
    /// settings, without opening the panel.
    QuantizeApply,
    /// Edit ▸ Quantize Options…: the quantize panel (grid, strength, swing, groove, humanize and
    /// the groove library) for the selected notes or clips.
    QuantizeOptions,
    /// View ▸ Front/Back.
    ToggleFlip,
    /// View ▸ Cables ▸ Show / Hover / Hide.
    Cables(CableVisibility),
    /// View ▸ Zoom In.
    ZoomIn,
    /// View ▸ Zoom Out.
    ZoomOut,
    /// View ▸ Actual Size.
    ZoomReset,
    /// View ▸ Device Browser.
    ToggleBrowser,
    /// View ▸ File Browser (the docked audio file panel on the left).
    ToggleFileBrowser,
    /// View ▸ Piano Keys (the on-screen keyboard strip above the status bar).
    TogglePianoKeys,
    /// Show or hide the Track Panel.
    ToggleTrackPanel,
    /// Edit ▸ Undo History: show or hide the list of undo steps docked on the right.
    ToggleHistory,
    /// Sort the rack (free, per track, auto group).
    SetRackSort(atomik_model::RackSort),
    /// Lay the rack columns out as one column (view only).
    ToggleSingleColumn,
    /// View ▸ Rack Navigator (the overview strip at the right of the rack).
    ToggleRackNavigator,
    /// View ▸ Arrangement (show or hide the song area below the transport bar).
    ToggleSong,
    /// View ▸ Piano Roll (open it on the selected or first note clip, or close it).
    TogglePianoRoll,
    /// View ▸ Sample Editor (open it on the selected or first sampler, or close it).
    ToggleSampleEditor,
    /// View ▸ Step Editor (open it on the selected or first drum machine, or
    /// close it).
    ToggleStepEditor,
    /// View > Editors > Tab Editor.
    ToggleTabEditor,
    /// View > Editors > Chord Sheet.
    ToggleChordSheet,
    /// View > Editors > Chord Trainer.
    ToggleChordTrainer,
    /// View > Editors > Switch Piano Roll and Tab.
    ToggleTabOrPianoRoll,
    /// View > Editors > Fretboard: the neck under the Tab Editor staff (closes the window when
    /// the fretboard is detached).
    ToggleFretboard,
    /// View > Editors > Detach Fretboard: the fretboard in a window of its own, or back under the
    /// staff.
    DetachFretboard,
    /// View > Detach Big Meter: the Big Meter in a window of its own, or back over the rack.
    DetachBigMeter,
    /// View > Editors > Fretboard Options > Left-handed: mirror the neck.
    FretboardLeftHanded,
    /// View > Editors > Fretboard Options > Chord Voicing: show the fingering of the chord at
    /// the playhead.
    FretboardVoicing,
    /// View > Editors > Fretboard Options: what the dots say.
    SetFretLabels(atomik_ui::FretLabels),
    /// View ▸ Slice Editor (open it on the selected or first loop slicer, or
    /// close it).
    ToggleSliceEditor,
    /// View > Editors > Next Editor: the next editor tab that can open, wrapping round.
    NextEditor,
    /// View > Editors > Previous Editor: the previous editor tab that can open, wrapping round.
    PreviousEditor,
    /// View > Editors > Back to Piano Roll (Esc in the other editors does the same).
    ShowPianoRoll,
    /// Transport ▸ … (play, stop, record, loop, metronome, return to zero).
    Transport(TransportAction),
    /// Transport ▸ Practice ▸ … (speed, count-in, speed trainer, loop the selection).
    Practice(PracticeAction),
    /// Transport ▸ Input Quantize.
    Quantize(InputQuantize),
    /// Options ▸ Pre-count (Ctrl+P): the count-in of a recording on or off. It is a setting
    /// (`pre_count_bars`), so the shell applies and saves it.
    TogglePreCount,
    /// Options ▸ Sync ▸ MIDI Clock Out: send MIDI clock to the ports of the Sync settings (a
    /// setting, so the shell applies and saves it).
    ToggleClockOut,
    /// Options ▸ Sync ▸ Send Clock While Stopped: keep sending the clock while the transport is
    /// stopped.
    ToggleClockWhileStopped,
    /// Options ▸ Sync ▸ Follow MIDI Clock: the transport follows the clock of the Sync settings'
    /// input port.
    ToggleClockIn,
    /// Options ▸ Sync ▸ Follow Tempo Only: a followed clock gives only its tempo (the transport
    /// stays the user's).
    ToggleClockTempoOnly,
    /// Options ▸ Sync ▸ Clock Lock: how tightly the song is held to the followed clock.
    SetClockLock(ClockLock),
    /// Options ▸ Chase Notes: the selected track's note chase on or off.
    ToggleChase,
    /// View > Show Console Links: draw the channel to master cables on the back of
    /// the rack (a channel otherwise shows "Output: Master").
    ToggleConsoleLinks,
    /// View > Show Device CPU: the share of the audio time each device takes, on its name plate (a
    /// container shows the sum of what is inside), and each channel strip shows its track's total.
    /// The engine times its devices all the time; this only shows the figures. Not saved: it
    /// starts off.
    ToggleCpuMeters,
    /// View > Big Meter: a large VU, PPM or peak meter with a hold marker and clip lamps for one
    /// pair of the Audio I/O sockets, floating over the rack. Not saved: it starts hidden.
    ToggleBigMeter,
    /// Turns the webcam controller on or off.
    ToggleCamera,
    /// Shows or hides the camera preview box.
    ToggleCameraPreview,
    /// Measures the user's wrist twist and still-hand jitter and sets the twist settings
    /// (turning the camera on); a second time cancels it.
    CalibrateCamera,
    /// View > Tempo Lane: the tempo curve lane between the ruler and the track lanes in the
    /// arrangement (saved with the view state).
    ToggleTempoLane,
    /// View > Energy Lane: the row above the arrangement's track lanes with the energy of every
    /// section and the flags of the energy map (saved with the view state). Turning it on measures
    /// the song when it has no result yet.
    ToggleEnergyLane,
    /// View > Lanes and Markers > Key Lane: the row above the arrangement's track lanes with the
    /// song key and its changes (saved with the view state).
    ToggleKeyLane,
    /// View > Lanes and Markers > Chord Lane: the row above the arrangement's track lanes with the
    /// chords of the song (saved with the view state).
    ToggleChordLane,
    /// Transport > Song Key: opens the picker on the song key.
    SetSongKey,
    /// Transport > Detect Song Key: reads the key from the notes of every note clip and sets it
    /// (one undo step).
    DetectKey,
    /// Edit > Audio Edits > Separate Stems... and the clip menu: opens the dialog that splits the
    /// selected audio clip into vocals, drums, bass and other, each on a new track.
    SeparateStems,
    /// Transport > Detect Key from Audio: reads the key from the audio of the selected clips (or
    /// of every audio clip) and sets it (one undo step).
    DetectKeyFromAudio,
    /// Transport > Detect Chords from Audio…: listens to the selected audio clips (or those in the
    /// loop) and opens the panel that previews their chords before they go into the chord lane.
    DetectChordsFromAudio,
    /// View > Refresh Energy Lane: measures the master again (the lane shows an out-of-date
    /// result faded).
    RefreshEnergyLane,
    /// View > Lanes and Markers > Video Row: the row above the arrangement's track lanes with the
    /// song's film as a clip bar and frame thumbnails (saved with the view state; the row only
    /// shows while the song has a film).
    ToggleVideoRow,
    /// Edit > Find Repetition: opens the panel that lists what the song plays three times or more
    /// unchanged, with a suggested variation for each.
    FindRepetition,
    /// View > Marker Strip: the strip of markers and ranges under the arrangement's ruler
    /// (saved with the view state).
    ToggleMarkerStrip,
    /// View > Song Overview: the whole song in miniature under the arrangement's ruler, with
    /// the frame that shows what the timeline shows (saved with the view state).
    ToggleSongOverview,
    /// View > Split Arrangement: two views of the song, one above the other, each with its own
    /// scroll and zoom and a draggable divider; the selection and every edit are shared (the
    /// split and the divider are saved with the view state).
    ToggleSplitArrangement,
    /// View > Editors > Launcher: the clip launcher in the lower pane (not saved).
    ToggleLauncher,
    /// Launcher > Back to Arrangement: every track plays its arrangement again, now.
    LauncherBack,
    /// Launcher > Stop All Clips: every slot stops at the next launch boundary.
    LauncherStopAll,
    /// Launcher > Record Launches: what is launched while recording is written to the arrangement.
    LauncherRecord,
    /// Launcher > New Scene: a scene row at the end.
    LauncherNewScene,
    /// Launcher > Scene Stops Empty Tracks.
    LauncherStopEmpty,
    /// Launcher > Launch Quantize: how long a launch waits.
    LauncherQuantize(atomik_model::LaunchQuantize),
    /// Launcher > Clip to Launcher: the selected arrangement clip goes into a slot of the launcher.
    LauncherFromArrangement,
    /// Launcher > Launcher Clip to Arrangement: the slot under the cursor goes to the playhead.
    LauncherToArrangement,
    /// View > Inspector: the strip under the arrangement's track lanes with the selected clips'
    /// position, length and loop as editable fields (saved with the view state).
    ToggleInspector,
    /// View > Marker List: the list of markers and ranges docked at the right edge of the
    /// arrangement (saved with the view state).
    ToggleMarkerList,
    /// Transport > Add Marker: a marker at the playhead.
    AddMarker,
    /// Transport > Add Range Marker from Loop.
    AddRangeFromLoop,
    /// Transport > Set End Marker at Playhead: the song End moves to the playhead.
    SetEndMarker,
    /// Transport > Set Left Locator at Playhead: the loop starts at the playhead.
    SetLeftLocator,
    /// Transport > Set Right Locator at Playhead: the loop ends at the playhead.
    SetRightLocator,
    /// Transport > Previous Marker: the playhead goes to the marker before it.
    PreviousMarker,
    /// Transport > Next Marker: the playhead goes to the marker after it.
    NextMarker,
    /// Mixer ▸ Console (F5): swap the arrangement and the console in the lower pane.
    ToggleConsole,
    /// Mixer ▸ Maximise Console (Shift+F5): the console over the rack, or back.
    MaximiseConsole,
    /// Mixer > Delete Channel (Delete in the console): removes the selected strips; a strip an
    /// instrument feeds goes with the instrument and its track.
    RemoveChannel,
    /// Mixer > Create Parallel Channel: a channel fed from the selected strip's parallel output.
    CreateParallel,
    /// Mixer > Sort Selected > By Name, By Type, By Track Order: reorders the selected channels,
    /// with their rack devices and tracks, in one undo step.
    SortChannels(SortKey),
    /// Mixer > Sends Follow Bus (on/off, undoable): post-fader sends scale with the bus fader and
    /// mute.
    ToggleSendFollow,
    /// Mixer > Link Faders (on/off, kept with the window state): a fader or send level of a strip
    /// in a VCA group moves the levels of the whole group by the same dB.
    LinkFaders,
    /// Mixer > Masking Map: opens the panel that analyses the channels for tracks that cover each
    /// other and de-masks a clash with a keyed Dynamic EQ band.
    MaskingMap,
    /// Mixer > Check Mix: opens the panel that analyses the song (levels, bass, low mids, peaks and
    /// mono) and lists what the mix needs, each finding with a one-click fix or a tool.
    CheckMix,
    /// Mixer > Translation Lens > Headphones: the master as it is (every lens switch off).
    LensHeadphones,
    /// Mixer > Translation Lens > Small Speaker: the master through a phone speaker's high-pass and
    /// presence (monitoring only; again to go back to headphones).
    LensSmallSpeaker,
    /// Mixer > Translation Lens > Club Sub: the master through a club system's high-pass at 32 Hz
    /// (monitoring only; again to go back to headphones).
    LensClubSub,
    /// Mixer > Translation Lens > Mono: the master summed to mono (monitoring only; a switch).
    LensMono,
    /// Mixer > Will the Bass Read?: opens the panel that renders a track or the master and reads
    /// how much of its bass a small speaker still plays through the harmonics.
    BassRead,
    /// Edit > Split Sub: the selected Mono Bass goes into a container with a mono sine sub layer and
    /// a low cut on the bass (one undo step).
    SplitSub,
    /// Mixer ▸ Add Channel…: show the console and open its "add channel" picker.
    AddChannel,
    /// Mixer ▸ Delay Compensation (on/off, undoable).
    ToggleCompensation,
    /// Mixer ▸ Align Returns (on/off, undoable): FX returns, sidechain keys and split paths are
    /// delay-compensated like the summing inputs.
    ToggleReturnAlignment,
    /// Mixer > MIDI Learn (on/off): while on, changing a control arms it for the next hardware
    /// control that moves.
    MidiLearn,
    /// Mixer > MIDI Mappings...: the panel that lists the project's mappings.
    MidiMappings,
    /// Mixer > Map Command: the next control moved on the hardware runs this command (undo, redo,
    /// previous or next track or preset).
    MapCommand(atomik_model::RemoteCommand),
    /// Mixer > Lock Surfaces to Selection (on/off): each control surface acts on the selected
    /// device whatever is selected later, or follows the selection again.
    LockSurfaces,
    /// Mixer > Export MIDI Mapping Preset...: the mappings as a preset file, by role.
    ExportMidiPreset,
    /// Mixer > Import MIDI Mapping Preset...: a preset file's mappings, added to the project.
    ImportMidiPreset,
    /// Mixer > Clear MIDI Mappings: removes every mapping (one undo step).
    ClearMidiMaps,
    /// Mixer > Macros...: the panel of the macro banks, their macros and assignments.
    MacroPanel,
    /// Mixer > New Macro Bank: a macro bank device at the end of the rack (one undo step).
    NewMacroBank,
    /// Help > Command Palette...: one window to find and run any command by name.
    CommandPalette,
    /// View > Find Parameter...: the search over every parameter of the project.
    FindParameter,
    /// View > Automation Follows Selection (on/off, kept in the workflow preferences): the
    /// arrangement shows the lane of the parameter being touched.
    FollowSelection,
    /// View > Show Automation Lane: the lane of the last parameter touched on the selected device.
    ShowParamLane,
    /// Mixer > Route to New Output Bus (Ctrl/Cmd+G): a new bus for the selected channels.
    RouteToNewBus,
    /// Mixer > Create VCA from Selection: a VCA group over the selected channels (the console's
    /// selection, the arrangement's tracks or the rack's devices, whichever has the focus).
    CreateVca,
    /// Mixer > Create VCA from Folder: a VCA group that follows the selected track folder (its
    /// members are the channels of the folder's tracks and stay so as tracks move in and out).
    CreateVcaForFolder,
    /// Mixer > Route Folder to New Bus: the selected track folder plays into a new output bus
    /// (`mixer.route_folder`); with a number, into the bus at that place in the console (counted
    /// from 1, `mixer.route_folder` with the number as its argument). The channels of the folder
    /// follow the tracks that move in and out.
    RouteFolder(Option<u32>),
    /// Mixer > Stop Routing Folder: the selected track folder stops playing into its bus.
    UnrouteFolder,
    /// Mixer > Add to VCA: the selected strips join the VCA group `id` (`mixer.add_to_vca` with
    /// the id as its argument), or the last group when there is none.
    AddToVca(Option<u32>),
    /// Mixer > Remove from VCA: the selected strips leave their groups.
    RemoveFromVca,
    /// Mixer > Delete VCA: the group `id` (`mixer.delete_vca` with the id as its argument), or
    /// the groups the selected strips are in.
    DeleteVca(Option<u32>),
    /// Mixer > Route Group to New Bus: the members of the VCA group `id` (`mixer.route_vca` with
    /// the id as its argument), or of the groups the selected strips are in, play into a new
    /// output bus; strips that join the group follow.
    RouteVca(Option<u32>),
    /// Mixer > Stop Routing Group: the group `id` (`mixer.unroute_vca` with the id as its
    /// argument), or the groups the selected strips are in, stop playing into their bus.
    UnrouteVca(Option<u32>),
    /// Mixer > Nest Group in Group: the groups the selected strips are in go inside the group `id`
    /// (`mixer.nest_vca` with the id as its argument), or the last group when there is none.
    NestVca(Option<u32>),
    /// Mixer > Take Group Out of Group: the group `id` (`mixer.unnest_vca` with the id as its
    /// argument), or the groups the selected strips are in, go back to the top.
    UnnestVca(Option<u32>),
    /// Mixer > Kick and Bass Check: opens the panel that checks how a kick track and a bass
    /// track add up in the sub range and offers fixes.
    KickBassCheck,
    /// Mixer > Store Snapshot: the mix as a new snapshot (named `A`, `B`, `1`, ...).
    StoreSnapshot,
    /// Mixer > Update Snapshot: overwrites a snapshot with the mix (`mixer.update_snapshot`, the
    /// id as its argument), the current one by default.
    UpdateSnapshot(Option<u32>),
    /// Mixer > Recall Snapshot: applies a snapshot (`mixer.recall_snapshot`, the id as its
    /// argument), the current one by default.
    RecallSnapshot(Option<u32>),
    /// Mixer > Recall Next Snapshot.
    RecallNextSnapshot,
    /// Mixer > Recall Previous Snapshot.
    RecallPreviousSnapshot,
    /// Mixer > Morph to Next Snapshot: moves the mix from the current snapshot to another over the
    /// morph time (`mixer.morph_snapshot`, the id as its argument; the next one by default).
    MorphSnapshot(Option<u32>),
    /// Mixer > Morph to Previous Snapshot.
    MorphPreviousSnapshot,
    /// Mixer > Morph Time: how long a morph takes, in seconds (`mixer.morph_time`).
    MorphTime(u8),
    /// Mixer > Reference > Listen to Reference: switches between the mix and the selected
    /// reference track (`mixer.toggle_reference`).
    ToggleReference,
    /// Mixer > Reference > Add Reference Track: picks an audio file (`mixer.add_reference`).
    AddReference,
    /// Mixer > Reference > Select Reference Track: the reference at this index
    /// (`mixer.select_reference`, counted from 1 as the argument).
    SelectReference(u8),
    /// Mixer > Reference > Next Reference Track (`mixer.next_reference`).
    NextReference,
    /// Mixer > Reference > Remove Reference Track: the selected one (`mixer.remove_reference`).
    RemoveReference,
    /// Mixer > Reference > Reference Start: `true` gives the selected reference the playhead as
    /// its own start, `false` makes it follow the playhead (`mixer.reference_cue`).
    ReferenceCue(bool),
    /// Mixer > Reference > Match Reference Level (`mixer.reference_match`).
    ReferenceMatch,
    /// Mixer > Reference > Band: limits the mix and the reference to a band
    /// (`mixer.reference_band`).
    ReferenceBand(ReferenceBand),
    /// Mixer > Reference > Stereo Solo: limits the mix and the reference to the mid or the side
    /// (`mixer.reference_solo`).
    ReferenceSolo(ReferenceSolo),
    /// Mixer > Reference > Reference Panel: the references and the decision zone
    /// (`mixer.reference_panel`).
    ReferencePanel,
    /// Mixer > Meter Mode: the ballistics of the console strip meters (`mixer.meter_mode`).
    MeterMode(MeterMode),
    /// Mixer > Snapshot Includes Effects: the current snapshot holds the effect parameters too.
    SnapshotEffects,
    /// Mixer > Compare A/B: starts comparing the mix with a snapshot (`mixer.compare_snapshot`,
    /// the id as its argument; the current one by default) and flips between the two while it is on.
    CompareSnapshot(Option<u32>),
    /// Mixer > End Compare: keeps the mix that is live.
    EndCompare,
    /// Mixer > Delete Snapshot: a snapshot (`mixer.delete_snapshot`, the id as its argument), the
    /// current one by default.
    DeleteSnapshot(Option<u32>),
    /// Mixer > Toggle Polarity: flips the input polarity of the selected strips (all inverted
    /// switch back to normal, otherwise all are inverted).
    TogglePolarity,
    /// Mixer > Bypass All Inserts: bypasses the insert effects of the selected strips (all
    /// bypassed switch back in, otherwise all are bypassed); each effect keeps its latency.
    BypassAllInserts,
    /// Mixer > Copy Channel Settings: the settings of the first selected strip, all of them or
    /// one section (`mixer.copy_settings`, `mixer.copy_settings_levels`, ...).
    CopySettings(SettingsSection),
    /// Mixer > Paste Channel Settings: the copied settings onto the selected strips.
    PasteSettings,
    /// Mixer > Reset Channel: the selected strips back to fresh ones, their routing kept.
    ResetStrip,
    /// Mixer > Lock / Unlock Channel: the selected strips locked (or unlocked when all are).
    LockChannel,
    /// Mixer > Clear Inserts: the insert chains of the selected strips emptied.
    ClearInserts,
    /// Create ▸ Create Instrument (Ctrl+I): the device browser in create mode, instruments only.
    CreateInstrument,
    /// Create ▸ Create Effect (Ctrl+E): the device browser in create mode, effects only.
    CreateEffect,
    /// Create ▸ Create Player: the device browser in create mode, note players only; the
    /// player is cabled into the stack of the selected device.
    CreatePlayer,
    /// Create ▸ Create Audio Track (Ctrl+T).
    CreateAudioTrack,
    /// Create ▸ Create Mixer Channel (Ctrl+Shift+M): the console's add-channel picker.
    CreateMixerChannel,
    /// View ▸ Rack (F6): show or hide the rack (a layout flag in `workflow.json`).
    ToggleRack,
    /// View ▸ Detach Rack (Cmd+Shift+F6): the rack in a window of its own, or back in the main
    /// window.
    DetachRack,
    /// View ▸ Detach Mixer (Cmd+Shift+F5): the console in a window of its own, or back in the
    /// lower pane.
    DetachConsole,
    /// View ▸ Detach Browser: the file browser in a window of its own, or docked again.
    DetachBrowser,
    /// View ▸ Panels ▸ Assistant (Cmd+Shift+A): the Assistant pane on the right of the window;
    /// again hides it.
    ToggleAssistant,
    /// Edit ▸ Ask Assistant about the Selection (Cmd+Shift+L): the prompt box for what the focused
    /// pane has selected.
    AskAssistantSelection,
    /// An entry of the "Ask Assistant" submenu of a context menu: a preset, the prompt box, or the
    /// way to the settings while no provider is set up.
    AskAssistant(AskAssistant),
    /// View ▸ Panels ▸ Detach Assistant: the Assistant pane in a window of its own, or docked
    /// again.
    DetachAssistant,
    /// View ▸ Spectrum EQ (F2): the floating analyser of the selected strip with its EQ points,
    /// in a window of its own; again closes it.
    ToggleSpectrumEq,
    /// View ▸ Video: the song's film at the song position, in a window of its own; again closes
    /// it.
    ToggleVideo,
    /// View ▸ Recording Meter: large input meters of the armed tracks, in a window of its own;
    /// again closes it.
    ToggleRecordingMeter,
    /// File ▸ Video ▸ Video Overlay: the timecode and frame number over the picture, off or on.
    ToggleVideoOverlay,
    /// View ▸ Sequencer Only (F7): hide the rack and the console; again restores the layout.
    SequencerOnly,
    /// View ▸ Clip Editor (F8): open the editor of the selected clip, or close the open one.
    ToggleEditor,
    /// Track ▸ Group Tracks: the selected tracks (or the tracks of the selected clips) into a
    /// new folder.
    GroupTracks,
    /// Track ▸ Ungroup: dissolve the selected folder, or the folder of the selected track.
    UngroupTracks,
    /// Track ▸ Collapse Folder / Expand Folder.
    ToggleFolder,
    /// Track ▸ Rename Folder…: type a new name for the selected folder.
    RenameFolder,
    /// Track ▸ Move Track Up (a selected folder moves with its tracks).
    MoveTrackUp,
    /// Track ▸ Move Track Down.
    MoveTrackDown,
    /// Track ▸ Rename Track…: type the name of the selected track.
    RenameTrack,
    /// Track ▸ Track Comment…: type the selected track's comment.
    TrackComment,
    /// Track > Delete Track and Device: the selected tracks and the devices that play them.
    DeleteTrackAndDevice,
    /// Track > Add Note Lane: one more note lane on the selected track.
    AddNoteLane,
    /// Track > Rename Note Lane...: type the name of the selected note lane.
    RenameNoteLane,
    /// Track > Delete Note Lane: the selected note lane (a track keeps one).
    DeleteNoteLane,
    /// Track > Mute Lane: mute or unmute the selected note lane.
    ToggleLaneMute,
    /// Track > Merge Note Lanes: the note lanes of the selected tracks onto their top lane.
    MergeNoteLanes,
    /// Track > Explode Notes to Lanes: the selected note clip, one lane per pitch.
    ExplodeNotes,
    /// Track ▸ Fold Automation Lanes (`true`) and Unfold Automation Lanes (`false`), of the
    /// selected tracks or of every track.
    FoldLanes(bool),
    /// Track ▸ Track Height: Small, Medium, Large or Fit, for the selected tracks or every track.
    TrackHeight(HeightPreset),
    /// Track ▸ Freeze Track: render the selected tracks through their instrument and insert chain
    /// and play the render instead.
    FreezeTrack,
    /// Track ▸ Freeze Track up to Selected Device: the same, as far as the rack's selected device.
    FreezeTrackToDevice,
    /// Track ▸ Freeze with Tail: keep the decay of reverbs and delays past the end of the clips.
    FreezeTail,
    /// Track ▸ Freeze with Strip: Freeze Track bakes the channel strip into the render.
    FreezeStrip,
    /// Track ▸ Cancel Freeze: stop the running render and drop the waiting ones.
    FreezeCancel,
    /// Track ▸ Unfreeze Track: the original track, instrument and effects again.
    UnfreezeTrack,
    /// Track ▸ Unfreeze Track and Keep Audio: also leave the render as a clip on a new track.
    UnfreezeTrackKeep,
    /// Track ▸ Bounce in Place: render the selected clips through the track's chain into a new
    /// audio track.
    BounceInPlace,
    /// Track ▸ Bounce in Place and Mute Originals.
    BounceInPlaceMute,
    /// Track ▸ Bounce Range in Place: the range selected on a lane, or the range between the
    /// locators, of each selected track into a new audio track.
    BounceRange,
    /// Track ▸ Re-render Frozen Track: render the selected frozen tracks again, still frozen.
    RefreezeTrack,
    /// Track > Direct Record: record the notes the selected tracks' players generate.
    DirectRecord,
    /// Track > Send Players to Track: render the players' notes into a new lane.
    SendPlayersToTrack,
    /// Track > Fold All Players.
    FoldPlayers,
    /// Track > Bypass All Players.
    BypassPlayers,
    /// Track > Players and the rack menu: Generate Progression on the selected Chord Wheel.
    WheelGenerate,
    /// Track > Players and the rack menu: Send Progression to Chord Lane.
    WheelToChordLane,
    /// Track > Players and the rack menu: Send Progression to Clip.
    WheelToClip,
    /// Track > Add Pattern Lane: the lane of the selected device's `pattern` param.
    AddPatternLane,
    /// Track > Add Reverb Send...: opens the wizard that gives the selected track a send to a new
    /// FX return with an EQ and a keyed Space Reverb.
    AddReverbSend,
    /// Track > Duck from...: a pop-up of the other tracks; the one chosen is the key of a
    /// compressor that ducks the selected track (the key is taken after the source's fader).
    DuckFrom,
    /// Track > Duck from (Pre-Fader)...: the same, with the key taken before the source's fader.
    DuckFromPre,
    /// Track > Gentle Pump: a quarter-note pump on the selected track, with no key.
    GentlePump,
    /// Track > Remove Ducking: takes the ducking devices off the selected track.
    RemoveDucking,
    /// Track > Rumble Maker: a rumble layer from the selected kick track on a new track, its tail
    /// made one of two ways.
    RumbleMaker(RumbleChoice),
    /// Track > Reverse Reverb Print: the reverse reverb swell of the selected clips or range on a
    /// new track, ending where the source starts.
    ReverseReverbPrint(SwellLength),
    /// Add Transition: a riser, an impact, a filter down, a silence on beat one or a fill at a
    /// section boundary (the marker or bar line a menu opened on, else the selected marker, else
    /// the boundary at or after the playhead).
    AddTransition(TransitionChoice),
    /// Track > Pattern Lane to Notes: the notes the lane's patterns play, on a new note lane.
    PatternLaneToNotes,
    /// Track > Edit Track Controllers: the piano roll on the pitch bend, aftertouch and CC lanes
    /// the selected note track holds outside its clips.
    EditTrackControllers,
    /// Track ▸ Bounce Clips to New Track (Dry): the selected clips as the instrument plays them,
    /// before the channel strip, on a new audio track.
    BounceClipDry,
    /// Track ▸ Bounce ▸ Bounce Clip to Sampler: the selected clips of a track rendered through
    /// its chain into a sample of the selected sampler (a new one when none is selected).
    BounceClipToSampler,
    /// Track ▸ Bounce ▸ Bounce Clip to WAV File...: the selected clips of a track rendered
    /// through its chain into a WAV file on disk.
    BounceClipToFile,
    /// Mixer ▸ Bounce Channels to Tracks: each selected strip as it sounds, on a new audio track.
    BounceChannels,
    /// Mixer ▸ Bounce Channels to Tracks (Before Fader): each selected channel with all its strip
    /// does but the fader and the pan.
    BounceChannelsPreFader,
    /// Mixer ▸ Bounce Channels to Tracks (Dry): each selected channel's source before the strip.
    BounceChannelsDry,
    /// Mixer ▸ Bounce Channels ▸ Mute Originals: Bounce Channels to Tracks mutes the bounced
    /// strips in the same undo step (the item is checked).
    BounceChannelsMute,
    /// Edit ▸ Reverse Audio: the selected audio clips play backwards (forwards again when they
    /// all do).
    AudioReverse,
    /// Audio ▸ Edit with ARA Plugin: the selected audio clips get an ARA edit made by
    /// the plugin at this place of the list of installed ARA plugins (sorted by name, 0 the
    /// first), and its editor opens.
    AraEdit(usize),
    /// Audio ▸ Open ARA Editor: the editor of the edit the selected clip points at.
    AraOpen,
    /// Audio ▸ Detach ARA Edit (Keep the Sound): the selected clips become plain
    /// clips on the audio the plugin made.
    AraRemoveKeep,
    /// Audio ▸ Detach ARA Edit (Restore the Original): the selected clips play their
    /// own file again.
    AraRemove,
    /// Audio ▸ Make ARA Edit Unique: the selected clips get an edit of their own.
    AraMakeUnique,
    /// Audio ▸ Reload ARA Plugin: starts the plugin of the selected clips again
    /// after it failed or crashed.
    AraReload,
    /// Edit ▸ Insert Bars at Locators: opens the loop range's length of empty time at the left
    /// locator, moving everything after it (one undo step).
    InsertBars,
    /// Edit ▸ Remove Bars at Locators: cuts the loop range out of the arrangement and closes the
    /// gap (one undo step).
    RemoveBars,
    /// Edit ▸ Reverse Note Starts (`false`) and Reverse Notes as Bars (`true`, a key or a script
    /// only): the selected note, automation and audio clips run backwards.
    ReverseClips(bool),
    /// Edit ▸ Reverse Clips: the same, with the notes mirrored the way the Interface preference
    /// says (as bars by default).
    ReverseClipsDefault,
    /// Edit ▸ Scale Tempo: the selected clips play at a percentage of their tempo.
    ScaleTempo(ScaleStep),
    /// Edit ▸ Chop Clips To: the selected clips are cut into pieces of this length.
    ChopClips(ChopStep),
    /// Edit, Cleanup Automation: thins the points of the selected automation clips, or of the
    /// automation lanes of the selected tracks.
    CleanupAutomation(ThinLevel),
    /// Edit: moves the selected automation clip into the selected note clip as a device-parameter
    /// lane that travels with the clip (one undo step).
    AutomationIntoClip,
    /// Edit: removes the device-parameter lanes of the selected note clips.
    ClearParamLanes,
    /// Edit ▸ Normalise Audio: the clip gain that brings the peak of each selected audio clip to
    /// 0 dBFS.
    AudioNormalise,
    /// Edit ▸ Normalise To: the clip gain that brings the peak, RMS or loudness of each selected
    /// audio clip to the target.
    AudioNormaliseTo(NormaliseTarget),
    /// Edit ▸ Strip Silence…: the panel that cuts the quiet parts out of the selected audio clips.
    AudioStripSilence,
    /// Edit ▸ Quantize Audio: the transients of the selected audio clips move to the grid (warp
    /// markers), with the strength and grid of the quantize options.
    AudioQuantize,
    /// Audio ▸ Warp Audio: the selected audio clips follow the song tempo (off again when they
    /// all do).
    AudioWarp,
    /// Audio ▸ Warp Mode: the stretch engine of the selected audio clips.
    AudioWarpMode(WarpMode),
    /// Audio ▸ Warp to Song Tempo: warp the selected audio clips at the tempo found in their
    /// audio.
    AudioWarpTempo,
    /// Audio ▸ Warp Loop as Bars: the whole asset from the clip's start is this many bars; the
    /// clip becomes that long and warps to the song tempo.
    AudioWarpBars(u32),
    /// Audio ▸ Warp Settings…: the panel of warp, mode, source tempo and transposition.
    AudioWarpPanel,
    /// Audio ▸ Transpose: the pitch of the selected audio clips, without changing their length.
    AudioTranspose(TransposeStep),
    /// Audio ▸ Audio to Notes…: the panel that extracts the notes of the selected audio clip (a
    /// pitched voice or a drum loop) into a note clip.
    AudioToNotes,
    /// Audio ▸ Clip Gain: a step up or down in dB, or back to 0 dB.
    AudioGain(GainStep),
    /// Audio ▸ Fade Shape: the curve of the fades of the selected audio clips.
    AudioFadeShape(FadeCurve),
    /// Audio ▸ Crossfade: the shape of the crossfade where a selected audio clip starts over an
    /// earlier one (`None`: a hard cut).
    AudioCrossfade(Option<FadeCurve>),
    /// Audio ▸ Fades: a 5 ms fade in and out on the selected audio clips (`true`), or no fades.
    AudioFades(bool),
    /// Audio ▸ Clear Gain Envelope.
    AudioClearEnvelope,
    /// Audio ▸ Settings….
    AudioSettings,
    /// Options ▸ Audio and MIDI Setup…: the first-run panel (device, test tone, latency, input
    /// and MIDI keyboard).
    AudioSetup,
    /// Options, Plugin Manager: find, tag, disable and rescan the installed plugins.
    PluginManager,
    /// Audio ▸ Plugins…: the third-party plugin settings, scan and list.
    PluginSettings,
    /// Audio ▸ Rescan MIDI Ports: open the enabled MIDI inputs that are not open (a controller
    /// plugged in since).
    RescanMidi,
    /// Audio ▸ Restart Audio.
    RestartAudio,
    /// Help ▸ Export Diagnostics…: one report (settings, plugin state, counters, the last crash
    /// and the log) to attach to an issue.
    ExportDiagnostics,
    /// Help ▸ Guided Tour: a new song and the floating panel that walks through making a first
    /// song (asks about unsaved changes).
    GuidedTour,
    /// Help ▸ First Beat Tour: a new song and the floating panel that walks through making a first
    /// beat (asks about unsaved changes).
    FirstBeatTour,
    /// A factory example project: a new unsaved song from the example at this place of the start
    /// screen's list of examples (asks about unsaved changes). Pointer only: it has no id.
    OpenExample(usize),
    /// Help ▸ Help Mode (Shift+F1): the Help panel explains the control under the pointer.
    HelpMode,
    /// Help ▸ Keyboard Shortcuts (F1): the shortcut list, with search and remapping.
    KeyboardShortcuts,
    /// Help ▸ Manual: the built-in manual, searchable and offline.
    Manual,
    /// Help ▸ Documentation: the project page with the documentation, in the browser.
    Documentation,
    /// Help ▸ Report an Issue: the project's issue forms, in the browser.
    ReportIssue,
    /// Help ▸ Check for Updates: asks the project page for the newest release now (with the
    /// question first while it is unanswered).
    CheckForUpdates,
    /// Help ▸ Assistant Send Log: every request the assistant made, with what it carried and cost.
    AssistantSendLog,
    /// Help ▸ About Atomik Rack…: the version, the licence and the notices.
    About,
    /// View ▸ Theme: dark, light, or the operating system's.
    SetTheme(ThemeChoice),
    /// View ▸ Theme ▸ Next Theme: the next theme of the list (built-in ones, then the user's).
    NextTheme,
    /// View ▸ Theme ▸ Theme Manager…: Settings, Themes tab.
    ThemeManager,
    /// View ▸ Application Zoom: the size of every window's content.
    AppZoom(ZoomChange),
    /// Window ▸ a window: bring it forward.
    FocusWindow(WindowKind),
    /// Window ▸ New Song Window: a new song in a window of its own, which takes the audio.
    NewSongWindow,
    /// Window ▸ Open Song in New Window…: a project or patch opened as a song of its own.
    OpenSongWindow,
    /// Window ▸ Close Song Window: ends this song and closes its windows (asks about unsaved
    /// changes). The last song cannot be closed this way: closing it quits.
    CloseSongWindow,
    /// Window ▸ Next Song: the song after this one takes the audio and the keys.
    NextSong,
    /// Window ▸ Previous Song.
    PreviousSong,
    /// Window ▸ a song: the song at this place of the list of open songs (0 is the first).
    ActivateSong(usize),
}

/// What an entry of the "Ask Assistant" submenu asks (`assist.ask` and its argument).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskAssistant {
    /// One of the presets, on what the menu was opened on.
    Preset(crate::assist::InlinePreset),
    /// The prompt box, on what the menu was opened on.
    Custom,
    /// No provider is set up and agreed to yet: opens the settings (or the consent question).
    Setup,
}

impl AskAssistant {
    /// The argument of the command (`make_variation`, `custom`, `setup`).
    pub fn arg(self) -> &'static str {
        match self {
            AskAssistant::Preset(p) => p.id(),
            AskAssistant::Custom => "custom",
            AskAssistant::Setup => "setup",
        }
    }

    /// The choice an argument names.
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "custom" => Some(AskAssistant::Custom),
            "setup" => Some(AskAssistant::Setup),
            other => crate::assist::InlinePreset::from_id(other).map(AskAssistant::Preset),
        }
    }
}

/// What View ▸ Application Zoom does to the zoom of every window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomChange {
    /// Sets the zoom to this percentage (one of [`crate::keymap_store::ZOOM_STEPS`]).
    To(u16),
    /// The next step up.
    In,
    /// The next step down.
    Out,
    /// Back to 100 %.
    Reset,
}

impl ZoomChange {
    /// The registry argument of `view.app_zoom`.
    pub fn arg(self) -> Option<&'static str> {
        match self {
            ZoomChange::To(p) => arg_of(APP_ZOOM_ARGS, p),
            ZoomChange::In => Some("in"),
            ZoomChange::Out => Some("out"),
            ZoomChange::Reset => Some("reset"),
        }
    }

    /// The change of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "in" => Some(ZoomChange::In),
            "out" => Some(ZoomChange::Out),
            "reset" => Some(ZoomChange::Reset),
            _ => num_arg(APP_ZOOM_ARGS, arg).map(ZoomChange::To),
        }
    }

    /// The zoom this change leads to from `percent`.
    pub fn apply(self, percent: u16) -> u16 {
        let steps = &crate::keymap_store::ZOOM_STEPS;
        let at = steps.iter().position(|&s| s == percent);
        match (self, at) {
            (ZoomChange::To(p), _) => crate::keymap_store::nearest_zoom(u64::from(p)),
            (ZoomChange::Reset, _) => 100,
            (ZoomChange::In, Some(i)) => steps[(i + 1).min(steps.len() - 1)],
            (ZoomChange::Out, Some(i)) => steps[i.saturating_sub(1)],
            (ZoomChange::In | ZoomChange::Out, None) => {
                crate::keymap_store::nearest_zoom(u64::from(percent))
            }
        }
    }
}

/// The registry argument of a window.
fn window_arg(kind: WindowKind) -> &'static str {
    match kind {
        WindowKind::Main => "main",
        WindowKind::Rack => "rack",
        WindowKind::Console => "mixer",
        WindowKind::SpectrumEq => "spectrum-eq",
        WindowKind::Browser => "browser",
        WindowKind::PianoKeys => "piano-keys",
        WindowKind::Video => "video",
        WindowKind::RecordingMeter => "recording-meter",
        WindowKind::Fretboard => "fretboard",
        WindowKind::BigMeter => "big-meter",
        WindowKind::Assistant => "assistant",
    }
}

/// The entry of `args` that spells `n`.
fn arg_of<N: ToString>(args: &'static [&'static str], n: N) -> Option<&'static str> {
    let n = n.to_string();
    args.iter().copied().find(|a| *a == n)
}

/// The `midi.map_command` argument of a command a control can be mapped to.
fn map_command_arg(c: atomik_model::RemoteCommand) -> Option<&'static str> {
    use atomik_model::RemoteCommand as R;
    Some(match c {
        R::Undo => "undo",
        R::Redo => "redo",
        R::SelectTrack { delta: -1 } => "track_prev",
        R::SelectTrack { delta: 1 } => "track_next",
        R::SelectPreset { delta: -1 } => "preset_prev",
        R::SelectPreset { delta: 1 } => "preset_next",
        _ => return None,
    })
    .filter(|a| MAP_COMMAND_ARGS.contains(a))
}

/// The command a `midi.map_command` argument spells.
fn map_command_from_arg(a: &str) -> Option<atomik_model::RemoteCommand> {
    atomik_model::RemoteCommand::ALL
        .into_iter()
        .find(|c| map_command_arg(*c) == Some(a))
}

/// The number an entry of `args` spells (`None` for a value `args` does not list).
fn num_arg<N: std::str::FromStr>(args: &[&str], a: &str) -> Option<N> {
    args.contains(&a).then(|| a.parse().ok())?
}

impl AppCommand {
    /// The registry command id and argument of this command, `None` only for
    /// `Transport(Locate(_))`, a pointer action that is not a command, and for the VCA and snapshot
    /// commands that name a group or a snapshot (`AddToVca(Some(_))`, `DeleteVca(Some(_))`,
    /// `RecallSnapshot(Some(_))` ...: their id is a runtime number, given as the argument of
    /// `mixer.add_to_vca`, `mixer.delete_vca`, `mixer.recall_snapshot` ...).
    pub fn command_id(&self) -> Option<(&'static str, Option<&'static str>)> {
        Some(match self {
            AppCommand::New => ("file.new", None),
            AppCommand::NewAtRate(r) => ("file.new_rate", Some(arg_of(RATE_ARGS, *r)?)),
            AppCommand::ConvertRate(r) => ("file.convert_rate", Some(arg_of(RATE_ARGS, *r)?)),
            AppCommand::SetMidiResolution(r) => ("file.midi_resolution", Some(r.id())),
            AppCommand::ToggleMidiChords => ("file.midi_import_chords", None),
            AppCommand::InputChannels(n) => (
                "audio.input_channels",
                Some(arg_of(INPUT_CHANNEL_ARGS, *n)?),
            ),
            AppCommand::OutputChannels(n) => (
                "audio.output_channels",
                Some(arg_of(OUTPUT_CHANNEL_ARGS, *n)?),
            ),
            AppCommand::Open => ("file.open", None),
            AppCommand::OpenRecent(i) => ("file.open_recent", Some(RECENT_ARGS.get(*i)?)),
            AppCommand::ClearRecent => ("file.clear_recent", None),
            AppCommand::NewFromTemplate(i) => ("file.new_template", Some(TEMPLATE_ARGS.get(*i)?)),
            AppCommand::SaveAsTemplate => ("file.save_template", None),
            AppCommand::ShowTemplateFolder => ("file.show_templates", None),
            AppCommand::SetDefaultSong => ("file.default_song_set", None),
            AppCommand::ResetDefaultSong => ("file.default_song_reset", None),
            AppCommand::SongInfo => ("file.song_info", None),
            AppCommand::StartScreen => ("file.start_screen", None),
            AppCommand::SaveVersion => ("file.save_version", None),
            AppCommand::Versions => ("file.versions", None),
            AppCommand::RestoreBackup => ("file.restore_backup", None),
            AppCommand::ExportArchive => ("file.export_archive", None),
            AppCommand::ShareProject => ("file.share_project", None),
            AppCommand::ImportArchive => ("file.import_archive", None),
            AppCommand::CancelArchive => ("file.cancel_archive", None),
            AppCommand::CheckFfmpeg => ("video.check_ffmpeg", None),
            AppCommand::PrepareVideo => ("video.prepare", None),
            AppCommand::CancelVideo => ("video.cancel", None),
            AppCommand::ImportVideo => ("video.import", None),
            AppCommand::ImportVideoAudio => ("video.import_audio", None),
            AppCommand::ImportVideoWithAudio => ("video.import_with_audio", None),
            AppCommand::KeepVideoAudio => ("video.keep_audio", None),
            AppCommand::RemoveVideo => ("video.remove", None),
            AppCommand::RelinkVideo => ("video.relink", None),
            AppCommand::MoveVideoToPlayhead => ("video.move_to_playhead", None),
            AppCommand::TrimVideoStart => ("video.trim_start", None),
            AppCommand::TrimVideoEnd => ("video.trim_end", None),
            AppCommand::Close => ("file.close", None),
            AppCommand::Save => ("file.save", None),
            AppCommand::SaveAs => ("file.save_as", None),
            AppCommand::ImportAudio => ("file.import_audio", None),
            AppCommand::ImportMidi => ("file.import_midi", None),
            AppCommand::ImportMidiSong => ("file.import_midi_song", None),
            AppCommand::ImportDawSong => ("file.import_daw_song", None),
            AppCommand::ImportTab => ("file.import_tab", None),
            AppCommand::ImportTabSong => ("file.import_tab_song", None),
            AppCommand::ImportSheet => ("file.import_sheet", None),
            AppCommand::SoundAnalyst => ("file.sound_analyst", None),
            AppCommand::DeliveryTargets => ("file.delivery_targets", None),
            AppCommand::PeakSurgeon => ("sequencer.peak_surgeon", None),
            AppCommand::RelinkAudio => ("file.relink_audio", None),
            AppCommand::CollectFiles => ("file.collect_files", None),
            AppCommand::CollectPreview => ("file.collect_preview", None),
            AppCommand::CancelCollect => ("file.cancel_collect", None),
            AppCommand::MoveProject => ("file.move_project", None),
            AppCommand::ExportPatch => ("file.export_patch", None),
            AppCommand::ExportMidiClip => ("file.export_midi_clip", None),
            AppCommand::ExportMidiTrack => ("file.export_midi_track", None),
            AppCommand::ExportMidiSong => ("file.export_midi_song", None),
            AppCommand::ExportTabMusicXml => ("file.export_tab_musicxml", None),
            AppCommand::ExportTabText => ("file.export_tab_text", None),
            AppCommand::ExportSheetText => ("file.export_sheet_text", None),
            AppCommand::ExportTabPdf => ("file.export_tab_pdf", None),
            AppCommand::ExportSheetPdf => ("file.export_sheet_pdf", None),
            AppCommand::ExportSongAudio => ("file.export_song_audio", None),
            AppCommand::ExportLoopAudio => ("file.export_loop_audio", None),
            AppCommand::ExportSelectionAudio => ("file.export_selection_audio", None),
            AppCommand::ExportStems => ("file.export_stems", None),
            AppCommand::ExportFilm => ("file.export_film", None),
            AppCommand::ExportFor(i) => ("file.export_for", Some(EXPORT_FOR_ARGS.get(*i)?)),
            AppCommand::ExportDeviceInfo => ("file.export_device_info", None),
            AppCommand::StressRack => ("file.stress_rack", None),
            AppCommand::StressSong => ("file.stress_song", None),
            AppCommand::Quit => ("file.quit", None),
            AppCommand::Undo => ("edit.undo", None),
            AppCommand::Redo => ("edit.redo", None),
            AppCommand::ToggleHistory => ("edit.history", None),
            AppCommand::Cut => ("edit.cut", None),
            AppCommand::Copy => ("edit.copy", None),
            AppCommand::Paste => ("edit.paste", None),
            AppCommand::Duplicate => ("edit.duplicate", None),
            AppCommand::Delete => ("edit.delete", None),
            AppCommand::SelectAll => ("edit.select_all", None),
            AppCommand::Combine => ("rack.combine", None),
            AppCommand::Uncombine => ("rack.uncombine", None),
            AppCommand::QuantizeApply => ("editor.quantize", None),
            AppCommand::QuantizeOptions => ("edit.quantize_options", None),
            AppCommand::ToggleFlip => ("view.toggle_flip", None),
            AppCommand::Cables(CableVisibility::Show) => ("view.cables", Some("show")),
            AppCommand::Cables(CableVisibility::HoverOnly) => ("view.cables", Some("hover")),
            AppCommand::Cables(CableVisibility::SelectedOnly) => ("view.cables", Some("selected")),
            AppCommand::Cables(CableVisibility::HideAutoRouted) => ("view.cables", Some("auto")),
            AppCommand::Cables(CableVisibility::Hide) => ("view.cables", Some("hide")),
            AppCommand::ZoomIn => ("view.zoom_in", None),
            AppCommand::ZoomOut => ("view.zoom_out", None),
            AppCommand::ZoomReset => ("view.zoom_reset", None),
            AppCommand::ToggleBrowser => ("view.toggle_browser", None),
            AppCommand::ToggleFileBrowser => ("view.toggle_file_browser", None),
            AppCommand::TogglePianoKeys => ("view.toggle_piano_keys", None),
            AppCommand::ToggleTrackPanel => ("view.toggle_track_panel", None),
            AppCommand::SetRackSort(m) => ("view.rack_sort", Some(m.word())),
            AppCommand::ToggleSingleColumn => ("view.toggle_single_column", None),
            AppCommand::ToggleSong => ("view.toggle_song", None),
            AppCommand::TogglePianoRoll => ("view.toggle_piano_roll", None),
            AppCommand::ToggleSampleEditor => ("view.toggle_sample_editor", None),
            AppCommand::ToggleStepEditor => ("view.toggle_step_editor", None),
            AppCommand::ToggleTabEditor => ("view.toggle_tab_editor", None),
            AppCommand::ToggleChordSheet => ("view.toggle_chord_sheet", None),
            AppCommand::ToggleChordTrainer => ("view.toggle_chord_trainer", None),
            AppCommand::ToggleTabOrPianoRoll => ("edit.toggle_tab_or_piano_roll", None),
            AppCommand::ToggleFretboard => ("view.toggle_fretboard", None),
            AppCommand::DetachFretboard => ("view.detach_fretboard", None),
            AppCommand::DetachBigMeter => ("view.detach_big_meter", None),
            AppCommand::FretboardLeftHanded => ("view.fretboard_left_handed", None),
            AppCommand::FretboardVoicing => ("view.fretboard_voicing", None),
            AppCommand::SetFretLabels(l) => ("view.fretboard_labels", Some(l.arg())),
            AppCommand::ToggleSliceEditor => ("view.toggle_slice_editor", None),
            AppCommand::NextEditor => ("view.next_editor", None),
            AppCommand::PreviousEditor => ("view.previous_editor", None),
            AppCommand::ShowPianoRoll => ("view.piano_roll", None),
            AppCommand::Transport(TransportAction::Play) => ("transport.play", None),
            AppCommand::Transport(TransportAction::Stop) => ("transport.stop", None),
            AppCommand::Transport(TransportAction::TogglePlay) => ("transport.play_stop", None),
            AppCommand::Transport(TransportAction::ReturnToZero) => ("transport.go_start", None),
            AppCommand::Transport(TransportAction::ToggleLoop) => ("transport.loop", None),
            AppCommand::Transport(TransportAction::ToggleRecord) => ("transport.record", None),
            AppCommand::Transport(TransportAction::ToggleMetronome) => {
                ("transport.metronome", None)
            }
            AppCommand::Transport(TransportAction::ToggleAutoLanes) => {
                ("transport.auto_create_lanes", None)
            }
            AppCommand::Transport(TransportAction::ClearOverride) => {
                ("transport.clear_override", None)
            }
            AppCommand::Transport(TransportAction::ToggleClipParams) => {
                ("transport.clip_param_recording", None)
            }
            AppCommand::Transport(TransportAction::ClipParamMode(m)) => {
                ("transport.clip_param_mode", Some(m.name()))
            }
            AppCommand::Transport(
                TransportAction::Locate(_)
                | TransportAction::Bars(_)
                | TransportAction::GoLocator(_),
            ) => return None,
            AppCommand::Transport(TransportAction::TapTempo) => ("transport.tap_tempo", None),
            AppCommand::Transport(TransportAction::Dub) => ("transport.dub", None),
            AppCommand::Transport(TransportAction::Alt) => ("transport.alt", None),
            AppCommand::Practice(a) => match a {
                PracticeAction::Speed(p) => {
                    ("practice.speed", Some(arg_of(PRACTICE_SPEED_ARGS, *p)?))
                }
                PracticeAction::SpeedUp => ("practice.speed_up", None),
                PracticeAction::SpeedDown => ("practice.speed_down", None),
                PracticeAction::CountIn(0) => ("practice.count_in", Some("off")),
                PracticeAction::CountIn(1) => ("practice.count_in", Some("1")),
                PracticeAction::CountIn(_) => ("practice.count_in", Some("2")),
                PracticeAction::ToggleTrainer => ("practice.trainer", None),
                PracticeAction::Trainer(v, up) => (
                    match v {
                        TrainerValue::Start => "practice.trainer_start",
                        TrainerValue::Step => "practice.trainer_step",
                        TrainerValue::After => "practice.trainer_after",
                        TrainerValue::Target => "practice.trainer_target",
                    },
                    Some(if *up { "up" } else { "down" }),
                ),
                PracticeAction::ToggleListen => ("practice.listen", None),
                PracticeAction::ListenInput => ("practice.listen_input", None),
                PracticeAction::ListenCalibrate => ("practice.listen_calibrate", None),
                PracticeAction::ListenClear => ("practice.listen_clear", None),
                PracticeAction::ListenOffset(up) => (
                    "practice.listen_offset",
                    Some(if *up { "up" } else { "down" }),
                ),
                PracticeAction::ListenThreshold(up) => (
                    "practice.listen_threshold",
                    Some(if *up { "up" } else { "down" }),
                ),
                PracticeAction::LoopSelection => ("practice.loop_selection", None),
            },
            AppCommand::TogglePreCount => ("transport.pre_count", None),
            AppCommand::ToggleClockOut => ("sync.clock_out", None),
            AppCommand::ToggleClockWhileStopped => ("sync.clock_while_stopped", None),
            AppCommand::ToggleClockIn => ("sync.follow_clock", None),
            AppCommand::ToggleClockTempoOnly => ("sync.follow_tempo_only", None),
            AppCommand::SetClockLock(ClockLock::Tight) => ("sync.clock_lock", Some("tight")),
            AppCommand::SetClockLock(ClockLock::Normal) => ("sync.clock_lock", Some("normal")),
            AppCommand::SetClockLock(ClockLock::Loose) => ("sync.clock_lock", Some("loose")),
            AppCommand::ToggleChase => ("sequencer.toggle_chase", None),
            AppCommand::Quantize(InputQuantize::OFF) => ("transport.input_quantize", Some("off")),
            AppCommand::Quantize(InputQuantize::EIGHTH) => {
                ("transport.input_quantize", Some("eighth"))
            }
            AppCommand::Quantize(InputQuantize::SIXTEENTH) => {
                ("transport.input_quantize", Some("sixteenth"))
            }
            // A grid the bar picked has no menu entry: it names the command without a value.
            AppCommand::Quantize(_) => ("transport.input_quantize", None),
            AppCommand::ToggleConsoleLinks => ("view.toggle_console_links", None),
            AppCommand::ToggleCpuMeters => ("view.toggle_cpu_meters", None),
            AppCommand::ToggleBigMeter => ("view.toggle_big_meter", None),
            AppCommand::ToggleCamera => ("camera.toggle", None),
            AppCommand::ToggleCameraPreview => ("camera.preview", None),
            AppCommand::CalibrateCamera => ("camera.calibrate", None),
            AppCommand::ToggleTempoLane => ("view.toggle_tempo_lane", None),
            AppCommand::ToggleEnergyLane => ("view.toggle_energy_lane", None),
            AppCommand::ToggleKeyLane => ("view.toggle_key_lane", None),
            AppCommand::ToggleChordLane => ("view.toggle_chord_lane", None),
            AppCommand::SetSongKey => ("transport.set_song_key", None),
            AppCommand::DetectKey => ("transport.detect_key", None),
            AppCommand::SeparateStems => ("audio.separate_stems", None),
            AppCommand::DetectKeyFromAudio => ("sequencer.detect_key_from_audio", None),
            AppCommand::DetectChordsFromAudio => ("sequencer.detect_chords_from_audio", None),
            AppCommand::RefreshEnergyLane => ("view.refresh_energy_lane", None),
            AppCommand::ToggleVideoRow => ("view.toggle_video_row", None),
            AppCommand::FindRepetition => ("sequencer.find_repetition", None),
            AppCommand::ToggleMarkerStrip => ("view.toggle_marker_strip", None),
            AppCommand::ToggleSongOverview => ("view.toggle_song_overview", None),
            AppCommand::ToggleSplitArrangement => ("view.toggle_split_arrangement", None),
            AppCommand::ToggleInspector => ("view.toggle_inspector", None),
            AppCommand::ToggleLauncher => ("view.toggle_launcher", None),
            AppCommand::LauncherBack => ("launcher.back_to_arrangement", None),
            AppCommand::LauncherStopAll => ("launcher.stop_all", None),
            AppCommand::LauncherRecord => ("launcher.record", None),
            AppCommand::LauncherNewScene => ("launcher.new_scene", None),
            AppCommand::LauncherStopEmpty => ("launcher.stop_empty", None),
            AppCommand::LauncherQuantize(q) => ("launcher.quantize", Some(quantize_word(*q))),
            AppCommand::LauncherFromArrangement => ("launcher.from_arrangement", None),
            AppCommand::LauncherToArrangement => ("launcher.to_arrangement", None),
            AppCommand::ToggleMarkerList => ("view.toggle_marker_list", None),
            AppCommand::AddMarker => ("transport.add_marker", None),
            AppCommand::AddRangeFromLoop => ("transport.add_range_from_loop", None),
            AppCommand::SetEndMarker => ("transport.set_end_marker", None),
            AppCommand::SetLeftLocator => ("transport.set_left_locator", None),
            AppCommand::SetRightLocator => ("transport.set_right_locator", None),
            AppCommand::PreviousMarker => ("transport.prev_marker", None),
            AppCommand::NextMarker => ("transport.next_marker", None),
            AppCommand::ToggleConsole => ("view.toggle_console", None),
            AppCommand::MaximiseConsole => ("view.maximise_console", None),
            AppCommand::AddChannel => ("mixer.add_channel", None),
            AppCommand::RouteToNewBus => ("mixer.route_to_new_bus", None),
            AppCommand::RemoveChannel => ("mixer.remove_channel", None),
            AppCommand::CreateParallel => ("mixer.create_parallel", None),
            AppCommand::SortChannels(SortKey::Name) => ("mixer.sort_by_name", None),
            AppCommand::SortChannels(SortKey::Type) => ("mixer.sort_by_type", None),
            AppCommand::SortChannels(SortKey::TrackOrder) => ("mixer.sort_by_track_order", None),
            AppCommand::ToggleSendFollow => ("mixer.toggle_send_follow", None),
            AppCommand::LinkFaders => ("mixer.link_faders", None),
            AppCommand::MaskingMap => ("mixer.masking_map", None),
            AppCommand::CheckMix => ("mixer.check_mix", None),
            AppCommand::LensHeadphones => ("mixer.lens_headphones", None),
            AppCommand::LensSmallSpeaker => ("mixer.lens_small_speaker", None),
            AppCommand::LensClubSub => ("mixer.lens_club_sub", None),
            AppCommand::LensMono => ("mixer.lens_mono", None),
            AppCommand::BassRead => ("mixer.bass_read", None),
            AppCommand::SplitSub => ("rack.split_sub", None),
            AppCommand::MeterMode(m) => ("mixer.meter_mode", Some(m.word())),
            AppCommand::CreateVcaForFolder => ("mixer.create_vca_for_folder", None),
            AppCommand::RouteFolder(None) => ("mixer.route_folder", None),
            AppCommand::RouteFolder(Some(_)) => return None,
            AppCommand::UnrouteFolder => ("mixer.unroute_folder", None),
            AppCommand::CreateVca => ("mixer.create_vca", None),
            AppCommand::AddToVca(None) => ("mixer.add_to_vca", None),
            AppCommand::DeleteVca(None) => ("mixer.delete_vca", None),
            AppCommand::RouteVca(None) => ("mixer.route_vca", None),
            AppCommand::UnrouteVca(None) => ("mixer.unroute_vca", None),
            AppCommand::NestVca(None) => ("mixer.nest_vca", None),
            AppCommand::UnnestVca(None) => ("mixer.unnest_vca", None),
            AppCommand::AddToVca(Some(_))
            | AppCommand::DeleteVca(Some(_))
            | AppCommand::RouteVca(Some(_))
            | AppCommand::UnrouteVca(Some(_))
            | AppCommand::NestVca(Some(_))
            | AppCommand::UnnestVca(Some(_)) => return None,
            AppCommand::RemoveFromVca => ("mixer.remove_from_vca", None),
            AppCommand::KickBassCheck => ("mixer.kick_bass_check", None),
            AppCommand::StoreSnapshot => ("mixer.store_snapshot", None),
            AppCommand::UpdateSnapshot(None) => ("mixer.update_snapshot", None),
            AppCommand::RecallSnapshot(None) => ("mixer.recall_snapshot", None),
            AppCommand::RecallNextSnapshot => ("mixer.recall_next_snapshot", None),
            AppCommand::RecallPreviousSnapshot => ("mixer.recall_previous_snapshot", None),
            AppCommand::MorphSnapshot(None) => ("mixer.morph_snapshot", None),
            AppCommand::MorphSnapshot(Some(_)) => return None,
            AppCommand::MorphPreviousSnapshot => ("mixer.morph_previous_snapshot", None),
            AppCommand::MorphTime(s) => ("mixer.morph_time", Some(arg_of(MORPH_TIME_ARGS, *s)?)),
            AppCommand::SnapshotEffects => ("mixer.snapshot_effects", None),
            AppCommand::ToggleReference => ("mixer.toggle_reference", None),
            AppCommand::AddReference => ("mixer.add_reference", None),
            AppCommand::SelectReference(n) => (
                "mixer.select_reference",
                Some(arg_of(REFERENCE_SELECT_ARGS, u16::from(*n) + 1)?),
            ),
            AppCommand::NextReference => ("mixer.next_reference", None),
            AppCommand::RemoveReference => ("mixer.remove_reference", None),
            AppCommand::ReferenceCue(on) => (
                "mixer.reference_cue",
                Some(REFERENCE_CUE_ARGS[usize::from(!*on)]),
            ),
            AppCommand::ReferenceMatch => ("mixer.reference_match", None),
            AppCommand::ReferencePanel => ("mixer.reference_panel", None),
            AppCommand::ReferenceBand(b) => (
                "mixer.reference_band",
                Some(
                    *ReferenceBand::ALL
                        .iter()
                        .position(|x| x == b)
                        .and_then(|i| REFERENCE_BAND_ARGS.get(i))?,
                ),
            ),
            AppCommand::ReferenceSolo(s) => (
                "mixer.reference_solo",
                Some(
                    *ReferenceSolo::ALL
                        .iter()
                        .position(|x| x == s)
                        .and_then(|i| REFERENCE_SOLO_ARGS.get(i))?,
                ),
            ),
            AppCommand::CompareSnapshot(None) => ("mixer.compare_snapshot", None),
            AppCommand::EndCompare => ("mixer.end_compare", None),
            AppCommand::DeleteSnapshot(None) => ("mixer.delete_snapshot", None),
            AppCommand::UpdateSnapshot(Some(_))
            | AppCommand::RecallSnapshot(Some(_))
            | AppCommand::CompareSnapshot(Some(_))
            | AppCommand::DeleteSnapshot(Some(_)) => return None,
            AppCommand::TogglePolarity => ("mixer.toggle_polarity", None),
            AppCommand::BypassAllInserts => ("mixer.bypass_all_inserts", None),
            AppCommand::CopySettings(s) => (s.command_id(), None),
            AppCommand::PasteSettings => ("mixer.paste_settings", None),
            AppCommand::LockChannel => ("mixer.lock_channel", None),
            AppCommand::ResetStrip => ("mixer.reset_strip", None),
            AppCommand::ClearInserts => ("mixer.clear_inserts", None),
            AppCommand::ToggleCompensation => ("mixer.toggle_compensation", None),
            AppCommand::ToggleReturnAlignment => ("mixer.toggle_return_alignment", None),
            AppCommand::MidiLearn => ("midi.learn", None),
            AppCommand::MidiMappings => ("midi.mappings", None),
            AppCommand::MapCommand(c) => ("midi.map_command", Some(map_command_arg(*c)?)),
            AppCommand::LockSurfaces => ("midi.lock_surfaces", None),
            AppCommand::ExportMidiPreset => ("midi.export_preset", None),
            AppCommand::ImportMidiPreset => ("midi.import_preset", None),
            AppCommand::ClearMidiMaps => ("midi.clear_maps", None),
            AppCommand::MacroPanel => ("macro.panel", None),
            AppCommand::NewMacroBank => ("macro.new_bank", None),
            AppCommand::CommandPalette => ("view.command_palette", None),
            AppCommand::FindParameter => ("view.find_parameter", None),
            AppCommand::FollowSelection => ("view.follow_selection", None),
            AppCommand::ShowParamLane => ("view.show_param_lane", None),
            AppCommand::CreateInstrument => ("create.instrument", None),
            AppCommand::CreateEffect => ("create.effect", None),
            AppCommand::CreatePlayer => ("create.player", None),
            AppCommand::CreateAudioTrack => ("create.audio_track", None),
            AppCommand::CreateMixerChannel => ("create.mixer_channel", None),
            AppCommand::ToggleRack => ("view.toggle_rack", None),
            AppCommand::ToggleRackNavigator => ("view.toggle_rack_navigator", None),
            AppCommand::SequencerOnly => ("view.sequencer_only", None),
            AppCommand::DetachRack => ("view.detach_rack", None),
            AppCommand::DetachConsole => ("view.detach_console", None),
            AppCommand::DetachBrowser => ("view.detach_browser", None),
            AppCommand::ToggleAssistant => ("view.toggle_assistant", None),
            AppCommand::AskAssistantSelection => ("assist.ask_selection", None),
            AppCommand::AskAssistant(a) => ("assist.ask", Some(a.arg())),
            AppCommand::DetachAssistant => ("view.detach_assistant", None),
            AppCommand::ToggleSpectrumEq => ("view.toggle_spectrum_eq", None),
            AppCommand::ToggleVideo => ("view.toggle_video", None),
            AppCommand::ToggleRecordingMeter => ("view.toggle_recording_meter", None),
            AppCommand::ToggleVideoOverlay => ("video.toggle_overlay", None),
            AppCommand::ToggleEditor => ("view.toggle_editor", None),
            AppCommand::GroupTracks => ("sequencer.group_tracks", None),
            AppCommand::UngroupTracks => ("sequencer.ungroup_tracks", None),
            AppCommand::ToggleFolder => ("sequencer.toggle_folder", None),
            AppCommand::RenameFolder => ("sequencer.rename_folder", None),
            AppCommand::MoveTrackUp => ("sequencer.move_track_up", None),
            AppCommand::MoveTrackDown => ("sequencer.move_track_down", None),
            AppCommand::RenameTrack => ("sequencer.rename_track", None),
            AppCommand::TrackComment => ("sequencer.track_comment", None),
            AppCommand::DeleteTrackAndDevice => ("sequencer.delete_track_and_device", None),
            AppCommand::AddNoteLane => ("sequencer.add_note_lane", None),
            AppCommand::RenameNoteLane => ("sequencer.rename_note_lane", None),
            AppCommand::DeleteNoteLane => ("sequencer.delete_note_lane", None),
            AppCommand::ToggleLaneMute => ("sequencer.toggle_lane_mute", None),
            AppCommand::MergeNoteLanes => ("sequencer.merge_note_lanes", None),
            AppCommand::ExplodeNotes => ("sequencer.explode_notes", None),
            AppCommand::FreezeTrack => ("sequencer.freeze_track", None),
            AppCommand::FreezeTrackToDevice => ("sequencer.freeze_track_to_device", None),
            AppCommand::FreezeTail => ("sequencer.freeze_tail", None),
            AppCommand::FreezeStrip => ("sequencer.freeze_strip", None),
            AppCommand::FreezeCancel => ("sequencer.freeze_cancel", None),
            AppCommand::UnfreezeTrack => ("sequencer.unfreeze_track", None),
            AppCommand::UnfreezeTrackKeep => ("sequencer.unfreeze_track_keep", None),
            AppCommand::BounceInPlace => ("sequencer.bounce_in_place", None),
            AppCommand::BounceInPlaceMute => ("sequencer.bounce_in_place_mute", None),
            AppCommand::BounceRange => ("sequencer.bounce_range", None),
            AppCommand::RefreezeTrack => ("sequencer.refreeze_track", None),
            AppCommand::DirectRecord => ("sequencer.direct_record", None),
            AppCommand::SendPlayersToTrack => ("sequencer.send_players_to_track", None),
            AppCommand::FoldPlayers => ("sequencer.fold_players", None),
            AppCommand::BypassPlayers => ("sequencer.bypass_players", None),
            AppCommand::WheelGenerate => ("rack.wheel_generate", None),
            AppCommand::WheelToChordLane => ("rack.wheel_to_chord_lane", None),
            AppCommand::WheelToClip => ("rack.wheel_to_clip", None),
            AppCommand::AddPatternLane => ("sequencer.add_pattern_lane", None),
            AppCommand::AddReverbSend => ("sequencer.add_reverb_send", None),
            AppCommand::DuckFrom => ("sequencer.duck_from", None),
            AppCommand::DuckFromPre => ("sequencer.duck_from_pre", None),
            AppCommand::GentlePump => ("sequencer.gentle_pump", None),
            AppCommand::RemoveDucking => ("sequencer.remove_ducking", None),
            AppCommand::RumbleMaker(c) => ("sequencer.rumble_maker", Some(c.arg())),
            AppCommand::AddTransition(c) => ("sequencer.add_transition", Some(c.arg())),
            AppCommand::ReverseReverbPrint(l) => ("sequencer.reverse_reverb_print", Some(l.arg())),
            AppCommand::PatternLaneToNotes => ("sequencer.pattern_lane_to_notes", None),
            AppCommand::EditTrackControllers => ("sequencer.track_controllers", None),
            AppCommand::BounceClipDry => ("sequencer.bounce_clip_dry", None),
            AppCommand::BounceClipToSampler => ("sequencer.bounce_clip_to_sampler", None),
            AppCommand::BounceClipToFile => ("sequencer.bounce_clip_to_file", None),
            AppCommand::BounceChannels => ("mixer.bounce_channels", None),
            AppCommand::BounceChannelsPreFader => ("mixer.bounce_channels_pre_fader", None),
            AppCommand::BounceChannelsDry => ("mixer.bounce_channels_dry", None),
            AppCommand::BounceChannelsMute => ("mixer.bounce_channels_mute", None),
            AppCommand::FoldLanes(true) => ("sequencer.fold_lanes", Some("fold")),
            AppCommand::FoldLanes(false) => ("sequencer.fold_lanes", Some("unfold")),
            AppCommand::TrackHeight(p) => ("sequencer.track_height", Some(p.arg())),
            AppCommand::AudioReverse => ("sequencer.audio_reverse", None),
            AppCommand::AraEdit(i) => ("sequencer.ara_edit", Some(ARA_EDIT_ARGS.get(*i)?)),
            AppCommand::AraOpen => ("sequencer.ara_open", None),
            AppCommand::AraRemoveKeep => ("sequencer.ara_remove_keep", None),
            AppCommand::AraRemove => ("sequencer.ara_remove", None),
            AppCommand::AraMakeUnique => ("sequencer.ara_make_unique", None),
            AppCommand::AraReload => ("sequencer.ara_reload", None),
            AppCommand::InsertBars => ("sequencer.insert_bars", None),
            AppCommand::RemoveBars => ("sequencer.remove_bars", None),
            AppCommand::ReverseClipsDefault => ("sequencer.reverse_clips", Some("default")),
            AppCommand::ReverseClips(true) => ("sequencer.reverse_clips", Some("bars")),
            AppCommand::ReverseClips(false) => ("sequencer.reverse_clips", Some("starts")),
            AppCommand::ScaleTempo(step) => ("sequencer.scale_tempo", Some(step.arg())),
            AppCommand::ChopClips(step) => ("sequencer.chop_clips", Some(step.arg())),
            AppCommand::CleanupAutomation(level) => {
                ("sequencer.cleanup_automation", Some(level.id()))
            }
            AppCommand::AutomationIntoClip => ("sequencer.automation_into_clip", None),
            AppCommand::ClearParamLanes => ("sequencer.clear_param_lanes", None),
            AppCommand::AudioNormalise => ("sequencer.audio_normalise", None),
            AppCommand::AudioNormaliseTo(t) => ("sequencer.audio_normalise_to", Some(t.arg())),
            AppCommand::AudioStripSilence => ("sequencer.audio_strip_silence", None),
            AppCommand::AudioQuantize => ("sequencer.audio_quantize", None),
            AppCommand::AudioWarp => ("sequencer.audio_warp", None),
            AppCommand::AudioWarpMode(mode) => ("sequencer.audio_warp_mode", Some(mode.id())),
            AppCommand::AudioWarpTempo => ("sequencer.audio_warp_tempo", None),
            AppCommand::AudioWarpBars(bars) => (
                "sequencer.audio_warp_bars",
                Some(match bars {
                    1 => "1",
                    2 => "2",
                    4 => "4",
                    8 => "8",
                    _ => "16",
                }),
            ),
            AppCommand::AudioWarpPanel => ("sequencer.audio_warp_panel", None),
            AppCommand::AudioToNotes => ("sequencer.audio_to_notes", None),
            AppCommand::AudioTranspose(step) => ("sequencer.audio_transpose", Some(step.arg())),
            AppCommand::AudioGain(step) => ("sequencer.audio_gain", Some(step.arg())),
            AppCommand::AudioFadeShape(curve) => ("sequencer.audio_fade_shape", Some(curve.id())),
            AppCommand::AudioCrossfade(curve) => (
                "sequencer.audio_crossfade",
                Some(curve.map_or("off", FadeCurve::id)),
            ),
            AppCommand::AudioFades(true) => ("sequencer.audio_fades", Some("declick")),
            AppCommand::AudioFades(false) => ("sequencer.audio_fades", Some("clear")),
            AppCommand::AudioClearEnvelope => ("sequencer.audio_envelope_clear", None),
            AppCommand::AudioSettings => ("audio.settings", None),
            AppCommand::AudioSetup => ("options.audio_setup", None),
            AppCommand::PluginManager => ("options.plugin_manager", None),
            AppCommand::PluginSettings => ("audio.plugins", None),
            AppCommand::RescanMidi => ("audio.rescan_midi", None),
            AppCommand::RestartAudio => ("audio.restart", None),
            AppCommand::ExportDiagnostics => ("help.export_diagnostics", None),
            AppCommand::GuidedTour => ("help.guided_tour", None),
            AppCommand::FirstBeatTour => ("help.first_beat_tour", None),
            AppCommand::OpenExample(_) => return None,
            AppCommand::HelpMode => ("help.hover_help", None),
            AppCommand::KeyboardShortcuts => ("help.keyboard_shortcuts", None),
            AppCommand::Manual => ("help.manual", None),
            AppCommand::Documentation => ("help.documentation", None),
            AppCommand::ReportIssue => ("help.report_issue", None),
            AppCommand::CheckForUpdates => ("help.check_for_updates", None),
            AppCommand::AssistantSendLog => ("help.assistant_send_log", None),
            AppCommand::About => ("help.about", None),
            AppCommand::SetTheme(t) => ("view.theme", Some(t.id())),
            AppCommand::NextTheme => ("view.next_theme", None),
            AppCommand::ThemeManager => ("view.theme_manager", None),
            AppCommand::AppZoom(z) => ("view.app_zoom", Some(z.arg()?)),
            AppCommand::FocusWindow(k) => ("view.focus_window", Some(window_arg(*k))),
            AppCommand::NewSongWindow => ("window.new_song", None),
            AppCommand::OpenSongWindow => ("window.open_song", None),
            AppCommand::CloseSongWindow => ("window.close_song", None),
            AppCommand::NextSong => ("window.next_song", None),
            AppCommand::PreviousSong => ("window.previous_song", None),
            AppCommand::ActivateSong(i) => ("window.song", Some(SONG_ARGS.get(*i)?)),
        })
    }

    /// The command a registry id (and argument) stands for, if the app has one: the inverse
    /// of [`Self::command_id`]. Ids of commands the shell does not run yet give `None`.
    pub fn from_command(id: &str, arg: Option<&str>) -> Option<AppCommand> {
        Some(match (id, arg) {
            ("file.new", None) => AppCommand::New,
            ("file.new_rate", Some(a)) => AppCommand::NewAtRate(num_arg(RATE_ARGS, a)?),
            ("file.convert_rate", Some(a)) => AppCommand::ConvertRate(num_arg(RATE_ARGS, a)?),
            ("file.midi_import_chords", None) => AppCommand::ToggleMidiChords,
            ("file.midi_resolution", Some(a)) => {
                AppCommand::SetMidiResolution(MidiResolution::from_id(a)?)
            }
            ("audio.input_channels", Some(a)) => {
                AppCommand::InputChannels(num_arg(INPUT_CHANNEL_ARGS, a)?)
            }
            ("audio.output_channels", Some(a)) => {
                AppCommand::OutputChannels(num_arg(OUTPUT_CHANNEL_ARGS, a)?)
            }
            ("file.open", None) => AppCommand::Open,
            ("file.open_recent", Some(n)) => {
                AppCommand::OpenRecent(RECENT_ARGS.iter().position(|a| *a == n)?)
            }
            ("file.clear_recent", None) => AppCommand::ClearRecent,
            ("file.new_template", Some(n)) => {
                AppCommand::NewFromTemplate(TEMPLATE_ARGS.iter().position(|a| *a == n)?)
            }
            ("file.save_template", None) => AppCommand::SaveAsTemplate,
            ("file.show_templates", None) => AppCommand::ShowTemplateFolder,
            ("file.default_song_set", None) => AppCommand::SetDefaultSong,
            ("file.default_song_reset", None) => AppCommand::ResetDefaultSong,
            ("file.song_info", None) => AppCommand::SongInfo,
            ("file.start_screen", None) => AppCommand::StartScreen,
            ("file.save_version", None) => AppCommand::SaveVersion,
            ("file.versions", None) => AppCommand::Versions,
            ("file.restore_backup", None) => AppCommand::RestoreBackup,
            ("file.export_archive", None) => AppCommand::ExportArchive,
            ("file.share_project", None) => AppCommand::ShareProject,
            ("file.import_archive", None) => AppCommand::ImportArchive,
            ("file.cancel_archive", None) => AppCommand::CancelArchive,
            ("video.check_ffmpeg", None) => AppCommand::CheckFfmpeg,
            ("video.prepare", None) => AppCommand::PrepareVideo,
            ("video.cancel", None) => AppCommand::CancelVideo,
            ("video.import", None) => AppCommand::ImportVideo,
            ("video.import_audio", None) => AppCommand::ImportVideoAudio,
            ("video.import_with_audio", None) => AppCommand::ImportVideoWithAudio,
            ("video.keep_audio", None) => AppCommand::KeepVideoAudio,
            ("video.remove", None) => AppCommand::RemoveVideo,
            ("video.relink", None) => AppCommand::RelinkVideo,
            ("video.move_to_playhead", None) => AppCommand::MoveVideoToPlayhead,
            ("video.trim_start", None) => AppCommand::TrimVideoStart,
            ("video.trim_end", None) => AppCommand::TrimVideoEnd,
            ("file.close", None) => AppCommand::Close,
            ("file.save", None) => AppCommand::Save,
            ("file.save_as", None) => AppCommand::SaveAs,
            ("file.import_audio", None) => AppCommand::ImportAudio,
            ("file.import_midi", None) => AppCommand::ImportMidi,
            ("file.import_midi_song", None) => AppCommand::ImportMidiSong,
            ("file.import_daw_song", None) => AppCommand::ImportDawSong,
            ("file.import_tab", None) => AppCommand::ImportTab,
            ("file.import_tab_song", None) => AppCommand::ImportTabSong,
            ("file.import_sheet", None) => AppCommand::ImportSheet,
            ("file.sound_analyst", None) => AppCommand::SoundAnalyst,
            ("file.delivery_targets", None) => AppCommand::DeliveryTargets,
            ("sequencer.peak_surgeon", None) => AppCommand::PeakSurgeon,
            ("file.relink_audio", None) => AppCommand::RelinkAudio,
            ("file.collect_files", None) => AppCommand::CollectFiles,
            ("file.collect_preview", None) => AppCommand::CollectPreview,
            ("file.cancel_collect", None) => AppCommand::CancelCollect,
            ("file.move_project", None) => AppCommand::MoveProject,
            ("file.export_patch", None) => AppCommand::ExportPatch,
            ("file.export_midi_clip", None) => AppCommand::ExportMidiClip,
            ("file.export_midi_track", None) => AppCommand::ExportMidiTrack,
            ("file.export_midi_song", None) => AppCommand::ExportMidiSong,
            ("file.export_tab_musicxml", None) => AppCommand::ExportTabMusicXml,
            ("file.export_tab_text", None) => AppCommand::ExportTabText,
            ("file.export_sheet_text", None) => AppCommand::ExportSheetText,
            ("file.export_tab_pdf", None) => AppCommand::ExportTabPdf,
            ("file.export_sheet_pdf", None) => AppCommand::ExportSheetPdf,
            ("file.export_song_audio", None) => AppCommand::ExportSongAudio,
            ("file.export_loop_audio", None) => AppCommand::ExportLoopAudio,
            ("file.export_selection_audio", None) => AppCommand::ExportSelectionAudio,
            ("file.export_stems", None) => AppCommand::ExportStems,
            ("file.export_film", None) => AppCommand::ExportFilm,
            ("file.export_for", Some(n)) => {
                AppCommand::ExportFor(EXPORT_FOR_ARGS.iter().position(|a| *a == n)?)
            }
            ("file.export_device_info", None) => AppCommand::ExportDeviceInfo,
            ("file.stress_rack", None) => AppCommand::StressRack,
            ("file.stress_song", None) => AppCommand::StressSong,
            ("file.quit", None) => AppCommand::Quit,
            ("edit.undo", None) => AppCommand::Undo,
            ("edit.redo", None) => AppCommand::Redo,
            ("edit.history", None) => AppCommand::ToggleHistory,
            ("edit.cut", None) => AppCommand::Cut,
            ("edit.copy", None) => AppCommand::Copy,
            ("edit.paste", None) => AppCommand::Paste,
            ("edit.duplicate", None) => AppCommand::Duplicate,
            ("edit.delete", None) => AppCommand::Delete,
            ("edit.select_all", None) => AppCommand::SelectAll,
            ("rack.combine", None) => AppCommand::Combine,
            ("rack.uncombine", None) => AppCommand::Uncombine,
            ("editor.quantize", None) => AppCommand::QuantizeApply,
            ("edit.quantize_options", None) => AppCommand::QuantizeOptions,
            ("view.toggle_flip", None) => AppCommand::ToggleFlip,
            ("view.cables", Some("show")) => AppCommand::Cables(CableVisibility::Show),
            ("view.cables", Some("hover")) => AppCommand::Cables(CableVisibility::HoverOnly),
            ("view.cables", Some("selected")) => AppCommand::Cables(CableVisibility::SelectedOnly),
            ("view.cables", Some("auto")) => AppCommand::Cables(CableVisibility::HideAutoRouted),
            ("view.cables", Some("hide")) => AppCommand::Cables(CableVisibility::Hide),
            ("view.zoom_in", None) => AppCommand::ZoomIn,
            ("view.zoom_out", None) => AppCommand::ZoomOut,
            ("view.zoom_reset", None) => AppCommand::ZoomReset,
            ("view.toggle_browser", None) => AppCommand::ToggleBrowser,
            ("view.toggle_file_browser", None) => AppCommand::ToggleFileBrowser,
            ("view.toggle_piano_keys", None) => AppCommand::TogglePianoKeys,
            ("view.toggle_track_panel", None) => AppCommand::ToggleTrackPanel,
            ("view.rack_sort", Some(a)) => {
                AppCommand::SetRackSort(atomik_model::RackSort::from_word(a)?)
            }
            ("view.toggle_single_column", None) => AppCommand::ToggleSingleColumn,
            ("view.toggle_song", None) => AppCommand::ToggleSong,
            ("view.toggle_piano_roll", None) => AppCommand::TogglePianoRoll,
            ("view.toggle_sample_editor", None) => AppCommand::ToggleSampleEditor,
            ("view.toggle_step_editor", None) => AppCommand::ToggleStepEditor,
            ("view.toggle_tab_editor", None) => AppCommand::ToggleTabEditor,
            ("view.toggle_chord_sheet", None) => AppCommand::ToggleChordSheet,
            ("view.toggle_chord_trainer", None) => AppCommand::ToggleChordTrainer,
            ("edit.toggle_tab_or_piano_roll", None) => AppCommand::ToggleTabOrPianoRoll,
            ("view.toggle_fretboard", None) => AppCommand::ToggleFretboard,
            ("view.detach_fretboard", None) => AppCommand::DetachFretboard,
            ("view.detach_big_meter", None) => AppCommand::DetachBigMeter,
            ("view.fretboard_left_handed", None) => AppCommand::FretboardLeftHanded,
            ("view.fretboard_voicing", None) => AppCommand::FretboardVoicing,
            ("view.fretboard_labels", Some(a)) => {
                AppCommand::SetFretLabels(atomik_ui::FretLabels::from_arg(a)?)
            }
            ("view.toggle_slice_editor", None) => AppCommand::ToggleSliceEditor,
            ("view.next_editor", None) => AppCommand::NextEditor,
            ("view.previous_editor", None) => AppCommand::PreviousEditor,
            ("view.piano_roll", None) => AppCommand::ShowPianoRoll,
            ("transport.tap_tempo", None) => AppCommand::Transport(TransportAction::TapTempo),
            ("transport.dub", None) => AppCommand::Transport(TransportAction::Dub),
            ("transport.alt", None) => AppCommand::Transport(TransportAction::Alt),
            ("transport.play", None) => AppCommand::Transport(TransportAction::Play),
            ("transport.stop", None) => AppCommand::Transport(TransportAction::Stop),
            ("transport.play_stop", None) => AppCommand::Transport(TransportAction::TogglePlay),
            ("transport.go_start", None) => AppCommand::Transport(TransportAction::ReturnToZero),
            ("transport.loop", None) => AppCommand::Transport(TransportAction::ToggleLoop),
            ("transport.record", None) => AppCommand::Transport(TransportAction::ToggleRecord),
            ("transport.metronome", None) => {
                AppCommand::Transport(TransportAction::ToggleMetronome)
            }
            ("transport.auto_create_lanes", None) => {
                AppCommand::Transport(TransportAction::ToggleAutoLanes)
            }
            ("transport.clear_override", None) => {
                AppCommand::Transport(TransportAction::ClearOverride)
            }
            ("transport.clip_param_recording", None) => {
                AppCommand::Transport(TransportAction::ToggleClipParams)
            }
            ("transport.clip_param_mode", Some(a)) if CLIP_PARAM_MODE_ARGS.contains(&a) => {
                AppCommand::Transport(TransportAction::ClipParamMode(
                    atomik_model::WriteMode::from_name(a)?,
                ))
            }
            ("practice.speed", Some(a)) => {
                AppCommand::Practice(PracticeAction::Speed(num_arg(PRACTICE_SPEED_ARGS, a)?))
            }
            ("practice.speed_up", None) => AppCommand::Practice(PracticeAction::SpeedUp),
            ("practice.speed_down", None) => AppCommand::Practice(PracticeAction::SpeedDown),
            ("practice.count_in", Some(a)) if PRACTICE_COUNT_IN_ARGS.contains(&a) => {
                AppCommand::Practice(PracticeAction::CountIn(a.parse().unwrap_or(0)))
            }
            ("practice.trainer", None) => AppCommand::Practice(PracticeAction::ToggleTrainer),
            (
                "practice.trainer_start"
                | "practice.trainer_step"
                | "practice.trainer_after"
                | "practice.trainer_target",
                Some(a @ ("up" | "down")),
            ) => AppCommand::Practice(PracticeAction::Trainer(
                match id {
                    "practice.trainer_start" => TrainerValue::Start,
                    "practice.trainer_step" => TrainerValue::Step,
                    "practice.trainer_after" => TrainerValue::After,
                    _ => TrainerValue::Target,
                },
                a == "up",
            )),
            ("practice.listen", None) => AppCommand::Practice(PracticeAction::ToggleListen),
            ("practice.listen_input", None) => AppCommand::Practice(PracticeAction::ListenInput),
            ("practice.listen_calibrate", None) => {
                AppCommand::Practice(PracticeAction::ListenCalibrate)
            }
            ("practice.listen_clear", None) => AppCommand::Practice(PracticeAction::ListenClear),
            ("practice.listen_offset", Some(a @ ("up" | "down"))) => {
                AppCommand::Practice(PracticeAction::ListenOffset(a == "up"))
            }
            ("practice.listen_threshold", Some(a @ ("up" | "down"))) => {
                AppCommand::Practice(PracticeAction::ListenThreshold(a == "up"))
            }
            ("practice.loop_selection", None) => {
                AppCommand::Practice(PracticeAction::LoopSelection)
            }
            ("transport.pre_count", None) => AppCommand::TogglePreCount,
            ("sync.clock_out", None) => AppCommand::ToggleClockOut,
            ("sync.clock_while_stopped", None) => AppCommand::ToggleClockWhileStopped,
            ("sync.follow_clock", None) => AppCommand::ToggleClockIn,
            ("sync.follow_tempo_only", None) => AppCommand::ToggleClockTempoOnly,
            ("sync.clock_lock", Some("tight")) => AppCommand::SetClockLock(ClockLock::Tight),
            ("sync.clock_lock", Some("normal")) => AppCommand::SetClockLock(ClockLock::Normal),
            ("sync.clock_lock", Some("loose")) => AppCommand::SetClockLock(ClockLock::Loose),
            ("sequencer.toggle_chase", None) => AppCommand::ToggleChase,
            ("transport.input_quantize", Some("off")) => AppCommand::Quantize(InputQuantize::OFF),
            ("transport.input_quantize", Some("eighth")) => {
                AppCommand::Quantize(InputQuantize::EIGHTH)
            }
            ("transport.input_quantize", Some("sixteenth")) => {
                AppCommand::Quantize(InputQuantize::SIXTEENTH)
            }
            // Any grid of the record grid menu, by its name (`1/8 triplet`, `1 bar`).
            ("transport.input_quantize", Some(a)) => AppCommand::Quantize(InputQuantize::on(
                atomik_ui::quantize_panel::GRIDS
                    .iter()
                    .find(|g| g.0 == a)?
                    .1,
            )),
            ("view.toggle_console_links", None) => AppCommand::ToggleConsoleLinks,
            ("view.toggle_cpu_meters", None) => AppCommand::ToggleCpuMeters,
            ("view.toggle_big_meter", None) => AppCommand::ToggleBigMeter,
            ("camera.toggle", None) => AppCommand::ToggleCamera,
            ("camera.preview", None) => AppCommand::ToggleCameraPreview,
            ("camera.calibrate", None) => AppCommand::CalibrateCamera,
            ("view.toggle_tempo_lane", None) => AppCommand::ToggleTempoLane,
            ("view.toggle_energy_lane", None) => AppCommand::ToggleEnergyLane,
            ("view.toggle_key_lane", None) => AppCommand::ToggleKeyLane,
            ("view.toggle_chord_lane", None) => AppCommand::ToggleChordLane,
            ("transport.set_song_key", None) => AppCommand::SetSongKey,
            ("transport.detect_key", None) => AppCommand::DetectKey,
            ("audio.separate_stems", None) => AppCommand::SeparateStems,
            ("sequencer.detect_key_from_audio", None) => AppCommand::DetectKeyFromAudio,
            ("sequencer.detect_chords_from_audio", None) => AppCommand::DetectChordsFromAudio,
            ("view.refresh_energy_lane", None) => AppCommand::RefreshEnergyLane,
            ("view.toggle_video_row", None) => AppCommand::ToggleVideoRow,
            ("sequencer.find_repetition", None) => AppCommand::FindRepetition,
            ("view.toggle_marker_strip", None) => AppCommand::ToggleMarkerStrip,
            ("view.toggle_song_overview", None) => AppCommand::ToggleSongOverview,
            ("view.toggle_split_arrangement", None) => AppCommand::ToggleSplitArrangement,
            ("view.toggle_inspector", None) => AppCommand::ToggleInspector,
            ("view.toggle_launcher", None) => AppCommand::ToggleLauncher,
            ("launcher.back_to_arrangement", None) => AppCommand::LauncherBack,
            ("launcher.stop_all", None) => AppCommand::LauncherStopAll,
            ("launcher.record", None) => AppCommand::LauncherRecord,
            ("launcher.new_scene", None) => AppCommand::LauncherNewScene,
            ("launcher.stop_empty", None) => AppCommand::LauncherStopEmpty,
            ("launcher.quantize", Some(a)) => AppCommand::LauncherQuantize(quantize_from_word(a)?),
            ("launcher.from_arrangement", None) => AppCommand::LauncherFromArrangement,
            ("launcher.to_arrangement", None) => AppCommand::LauncherToArrangement,
            ("view.toggle_marker_list", None) => AppCommand::ToggleMarkerList,
            ("transport.add_marker", None) => AppCommand::AddMarker,
            ("transport.add_range_from_loop", None) => AppCommand::AddRangeFromLoop,
            ("transport.set_end_marker", None) => AppCommand::SetEndMarker,
            ("transport.set_left_locator", None) => AppCommand::SetLeftLocator,
            ("transport.set_right_locator", None) => AppCommand::SetRightLocator,
            ("transport.prev_marker", None) => AppCommand::PreviousMarker,
            ("transport.next_marker", None) => AppCommand::NextMarker,
            ("view.toggle_console", None) => AppCommand::ToggleConsole,
            ("view.maximise_console", None) => AppCommand::MaximiseConsole,
            ("mixer.add_channel", None) => AppCommand::AddChannel,
            ("mixer.route_to_new_bus", None) => AppCommand::RouteToNewBus,
            ("mixer.remove_channel", None) => AppCommand::RemoveChannel,
            ("mixer.create_parallel", None) => AppCommand::CreateParallel,
            ("mixer.sort_by_name", None) => AppCommand::SortChannels(SortKey::Name),
            ("mixer.sort_by_type", None) => AppCommand::SortChannels(SortKey::Type),
            ("mixer.sort_by_track_order", None) => AppCommand::SortChannels(SortKey::TrackOrder),
            ("mixer.toggle_send_follow", None) => AppCommand::ToggleSendFollow,
            ("mixer.link_faders", None) => AppCommand::LinkFaders,
            ("mixer.masking_map", None) => AppCommand::MaskingMap,
            ("mixer.check_mix", None) => AppCommand::CheckMix,
            ("mixer.lens_headphones", None) => AppCommand::LensHeadphones,
            ("mixer.lens_small_speaker", None) => AppCommand::LensSmallSpeaker,
            ("mixer.lens_club_sub", None) => AppCommand::LensClubSub,
            ("mixer.lens_mono", None) => AppCommand::LensMono,
            ("mixer.bass_read", None) => AppCommand::BassRead,
            ("rack.split_sub", None) => AppCommand::SplitSub,
            ("mixer.meter_mode", Some(a)) => AppCommand::MeterMode(MeterMode::from_word(a)?),
            ("mixer.create_vca_for_folder", None) => AppCommand::CreateVcaForFolder,
            ("mixer.route_folder", None) => AppCommand::RouteFolder(None),
            ("mixer.route_folder", Some(n)) => {
                return n
                    .parse()
                    .ok()
                    .filter(|n| *n > 0)
                    .map(|n| AppCommand::RouteFolder(Some(n)));
            }
            ("mixer.unroute_folder", None) => AppCommand::UnrouteFolder,
            ("mixer.create_vca", None) => AppCommand::CreateVca,
            ("mixer.add_to_vca", None) => AppCommand::AddToVca(None),
            ("mixer.add_to_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::AddToVca(Some(id)));
            }
            ("mixer.remove_from_vca", None) => AppCommand::RemoveFromVca,
            ("mixer.kick_bass_check", None) => AppCommand::KickBassCheck,
            ("mixer.store_snapshot", None) => AppCommand::StoreSnapshot,
            ("mixer.update_snapshot", None) => AppCommand::UpdateSnapshot(None),
            ("mixer.recall_snapshot", None) => AppCommand::RecallSnapshot(None),
            ("mixer.recall_next_snapshot", None) => AppCommand::RecallNextSnapshot,
            ("mixer.recall_previous_snapshot", None) => AppCommand::RecallPreviousSnapshot,
            ("mixer.morph_snapshot", None) => AppCommand::MorphSnapshot(None),
            ("mixer.morph_snapshot", Some(id)) => {
                return id
                    .parse()
                    .ok()
                    .map(|id| AppCommand::MorphSnapshot(Some(id)));
            }
            ("mixer.morph_previous_snapshot", None) => AppCommand::MorphPreviousSnapshot,
            ("mixer.morph_time", Some(a)) => AppCommand::MorphTime(num_arg(MORPH_TIME_ARGS, a)?),
            ("mixer.snapshot_effects", None) => AppCommand::SnapshotEffects,
            ("mixer.toggle_reference", None) => AppCommand::ToggleReference,
            ("mixer.add_reference", None) => AppCommand::AddReference,
            ("mixer.select_reference", Some(a)) => {
                let n: u8 = num_arg(REFERENCE_SELECT_ARGS, a)?;
                AppCommand::SelectReference(n - 1)
            }
            ("mixer.next_reference", None) => AppCommand::NextReference,
            ("mixer.remove_reference", None) => AppCommand::RemoveReference,
            ("mixer.reference_cue", Some(a)) => {
                AppCommand::ReferenceCue(REFERENCE_CUE_ARGS.iter().position(|x| *x == a)? == 0)
            }
            ("mixer.reference_match", None) => AppCommand::ReferenceMatch,
            ("mixer.reference_panel", None) => AppCommand::ReferencePanel,
            ("mixer.reference_band", Some(a)) => AppCommand::ReferenceBand(
                *REFERENCE_BAND_ARGS
                    .iter()
                    .position(|x| *x == a)
                    .and_then(|i| ReferenceBand::ALL.get(i))?,
            ),
            ("mixer.reference_solo", Some(a)) => AppCommand::ReferenceSolo(
                *REFERENCE_SOLO_ARGS
                    .iter()
                    .position(|x| *x == a)
                    .and_then(|i| ReferenceSolo::ALL.get(i))?,
            ),
            ("mixer.compare_snapshot", None) => AppCommand::CompareSnapshot(None),
            ("mixer.end_compare", None) => AppCommand::EndCompare,
            ("mixer.delete_snapshot", None) => AppCommand::DeleteSnapshot(None),
            ("mixer.update_snapshot", Some(id)) => {
                return id
                    .parse()
                    .ok()
                    .map(|id| AppCommand::UpdateSnapshot(Some(id)));
            }
            ("mixer.recall_snapshot", Some(id)) => {
                return id
                    .parse()
                    .ok()
                    .map(|id| AppCommand::RecallSnapshot(Some(id)));
            }
            ("mixer.compare_snapshot", Some(id)) => {
                return id
                    .parse()
                    .ok()
                    .map(|id| AppCommand::CompareSnapshot(Some(id)));
            }
            ("mixer.delete_snapshot", Some(id)) => {
                return id
                    .parse()
                    .ok()
                    .map(|id| AppCommand::DeleteSnapshot(Some(id)));
            }
            ("mixer.toggle_polarity", None) => AppCommand::TogglePolarity,
            ("mixer.bypass_all_inserts", None) => AppCommand::BypassAllInserts,
            (id, None) if SettingsSection::from_command_id(id).is_some() => {
                return SettingsSection::from_command_id(id).map(AppCommand::CopySettings);
            }
            ("mixer.paste_settings", None) => AppCommand::PasteSettings,
            ("mixer.lock_channel", None) => AppCommand::LockChannel,
            ("mixer.reset_strip", None) => AppCommand::ResetStrip,
            ("mixer.clear_inserts", None) => AppCommand::ClearInserts,
            ("mixer.delete_vca", None) => AppCommand::DeleteVca(None),
            ("mixer.delete_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::DeleteVca(Some(id)));
            }
            ("mixer.route_vca", None) => AppCommand::RouteVca(None),
            ("mixer.route_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::RouteVca(Some(id)));
            }
            ("mixer.unroute_vca", None) => AppCommand::UnrouteVca(None),
            ("mixer.unroute_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::UnrouteVca(Some(id)));
            }
            ("mixer.nest_vca", None) => AppCommand::NestVca(None),
            ("mixer.nest_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::NestVca(Some(id)));
            }
            ("mixer.unnest_vca", None) => AppCommand::UnnestVca(None),
            ("mixer.unnest_vca", Some(id)) => {
                return id.parse().ok().map(|id| AppCommand::UnnestVca(Some(id)));
            }
            ("mixer.toggle_compensation", None) => AppCommand::ToggleCompensation,
            ("mixer.toggle_return_alignment", None) => AppCommand::ToggleReturnAlignment,
            ("midi.learn", None) => AppCommand::MidiLearn,
            ("midi.mappings", None) => AppCommand::MidiMappings,
            ("midi.map_command", Some(a)) => AppCommand::MapCommand(map_command_from_arg(a)?),
            ("midi.lock_surfaces", None) => AppCommand::LockSurfaces,
            ("midi.export_preset", None) => AppCommand::ExportMidiPreset,
            ("midi.import_preset", None) => AppCommand::ImportMidiPreset,
            ("midi.clear_maps", None) => AppCommand::ClearMidiMaps,
            ("macro.panel", None) => AppCommand::MacroPanel,
            ("macro.new_bank", None) => AppCommand::NewMacroBank,
            ("view.command_palette", None) => AppCommand::CommandPalette,
            ("view.find_parameter", None) => AppCommand::FindParameter,
            ("view.follow_selection", None) => AppCommand::FollowSelection,
            ("view.show_param_lane", None) => AppCommand::ShowParamLane,
            ("create.instrument", None) => AppCommand::CreateInstrument,
            ("create.effect", None) => AppCommand::CreateEffect,
            ("create.player", None) => AppCommand::CreatePlayer,
            ("create.audio_track", None) => AppCommand::CreateAudioTrack,
            ("create.mixer_channel", None) => AppCommand::CreateMixerChannel,
            ("view.toggle_rack", None) => AppCommand::ToggleRack,
            ("view.toggle_rack_navigator", None) => AppCommand::ToggleRackNavigator,
            ("view.sequencer_only", None) => AppCommand::SequencerOnly,
            ("view.detach_rack", None) => AppCommand::DetachRack,
            ("view.detach_console", None) => AppCommand::DetachConsole,
            ("view.detach_browser", None) => AppCommand::DetachBrowser,
            ("view.toggle_assistant", None) => AppCommand::ToggleAssistant,
            ("assist.ask_selection", None) => AppCommand::AskAssistantSelection,
            ("assist.ask", Some(a)) => AppCommand::AskAssistant(AskAssistant::from_arg(a)?),
            ("view.detach_assistant", None) => AppCommand::DetachAssistant,
            ("view.toggle_spectrum_eq", None) => AppCommand::ToggleSpectrumEq,
            ("view.toggle_video", None) => AppCommand::ToggleVideo,
            ("view.toggle_recording_meter", None) => AppCommand::ToggleRecordingMeter,
            ("video.toggle_overlay", None) => AppCommand::ToggleVideoOverlay,
            ("view.toggle_editor", None) => AppCommand::ToggleEditor,
            ("sequencer.group_tracks", None) => AppCommand::GroupTracks,
            ("sequencer.ungroup_tracks", None) => AppCommand::UngroupTracks,
            ("sequencer.toggle_folder", None) => AppCommand::ToggleFolder,
            ("sequencer.rename_folder", None) => AppCommand::RenameFolder,
            ("sequencer.move_track_up", None) => AppCommand::MoveTrackUp,
            ("sequencer.move_track_down", None) => AppCommand::MoveTrackDown,
            ("sequencer.rename_track", None) => AppCommand::RenameTrack,
            ("sequencer.track_comment", None) => AppCommand::TrackComment,
            ("sequencer.delete_track_and_device", None) => AppCommand::DeleteTrackAndDevice,
            ("sequencer.add_note_lane", None) => AppCommand::AddNoteLane,
            ("sequencer.rename_note_lane", None) => AppCommand::RenameNoteLane,
            ("sequencer.delete_note_lane", None) => AppCommand::DeleteNoteLane,
            ("sequencer.toggle_lane_mute", None) => AppCommand::ToggleLaneMute,
            ("sequencer.merge_note_lanes", None) => AppCommand::MergeNoteLanes,
            ("sequencer.explode_notes", None) => AppCommand::ExplodeNotes,
            ("sequencer.freeze_track", None) => AppCommand::FreezeTrack,
            ("sequencer.freeze_track_to_device", None) => AppCommand::FreezeTrackToDevice,
            ("sequencer.freeze_tail", None) => AppCommand::FreezeTail,
            ("sequencer.freeze_strip", None) => AppCommand::FreezeStrip,
            ("sequencer.freeze_cancel", None) => AppCommand::FreezeCancel,
            ("sequencer.unfreeze_track", None) => AppCommand::UnfreezeTrack,
            ("sequencer.unfreeze_track_keep", None) => AppCommand::UnfreezeTrackKeep,
            ("sequencer.bounce_in_place", None) => AppCommand::BounceInPlace,
            ("sequencer.bounce_in_place_mute", None) => AppCommand::BounceInPlaceMute,
            ("sequencer.bounce_range", None) => AppCommand::BounceRange,
            ("sequencer.refreeze_track", None) => AppCommand::RefreezeTrack,
            ("sequencer.direct_record", None) => AppCommand::DirectRecord,
            ("sequencer.send_players_to_track", None) => AppCommand::SendPlayersToTrack,
            ("sequencer.fold_players", None) => AppCommand::FoldPlayers,
            ("sequencer.bypass_players", None) => AppCommand::BypassPlayers,
            ("rack.wheel_generate", None) => AppCommand::WheelGenerate,
            ("rack.wheel_to_chord_lane", None) => AppCommand::WheelToChordLane,
            ("rack.wheel_to_clip", None) => AppCommand::WheelToClip,
            ("sequencer.add_pattern_lane", None) => AppCommand::AddPatternLane,
            ("sequencer.add_reverb_send", None) => AppCommand::AddReverbSend,
            ("sequencer.duck_from", None) => AppCommand::DuckFrom,
            ("sequencer.duck_from_pre", None) => AppCommand::DuckFromPre,
            ("sequencer.gentle_pump", None) => AppCommand::GentlePump,
            ("sequencer.remove_ducking", None) => AppCommand::RemoveDucking,
            ("sequencer.add_transition", Some(arg)) => {
                return TransitionChoice::from_arg(arg).map(AppCommand::AddTransition);
            }
            ("sequencer.rumble_maker", Some(arg)) => {
                return RumbleChoice::from_arg(arg).map(AppCommand::RumbleMaker);
            }
            ("sequencer.reverse_reverb_print", Some(arg)) => {
                return SwellLength::from_arg(arg).map(AppCommand::ReverseReverbPrint);
            }
            ("sequencer.pattern_lane_to_notes", None) => AppCommand::PatternLaneToNotes,
            ("sequencer.track_controllers", None) => AppCommand::EditTrackControllers,
            ("sequencer.bounce_clip_dry", None) => AppCommand::BounceClipDry,
            ("sequencer.bounce_clip_to_sampler", None) => AppCommand::BounceClipToSampler,
            ("sequencer.bounce_clip_to_file", None) => AppCommand::BounceClipToFile,
            ("mixer.bounce_channels", None) => AppCommand::BounceChannels,
            ("mixer.bounce_channels_pre_fader", None) => AppCommand::BounceChannelsPreFader,
            ("mixer.bounce_channels_dry", None) => AppCommand::BounceChannelsDry,
            ("mixer.bounce_channels_mute", None) => AppCommand::BounceChannelsMute,
            ("sequencer.fold_lanes", Some("fold")) => AppCommand::FoldLanes(true),
            ("sequencer.fold_lanes", Some("unfold")) => AppCommand::FoldLanes(false),
            ("sequencer.track_height", Some(arg)) => {
                return HeightPreset::from_arg(arg).map(AppCommand::TrackHeight);
            }
            ("sequencer.audio_reverse", None) => AppCommand::AudioReverse,
            ("sequencer.ara_edit", None) => AppCommand::AraEdit(0),
            ("sequencer.ara_edit", Some(a)) => {
                AppCommand::AraEdit(ARA_EDIT_ARGS.iter().position(|x| *x == a)?)
            }
            ("sequencer.ara_open", None) => AppCommand::AraOpen,
            ("sequencer.ara_remove_keep", None) => AppCommand::AraRemoveKeep,
            ("sequencer.ara_remove", None) => AppCommand::AraRemove,
            ("sequencer.ara_make_unique", None) => AppCommand::AraMakeUnique,
            ("sequencer.ara_reload", None) => AppCommand::AraReload,
            ("sequencer.insert_bars", None) => AppCommand::InsertBars,
            ("sequencer.remove_bars", None) => AppCommand::RemoveBars,
            ("sequencer.reverse_clips", None | Some("default")) => AppCommand::ReverseClipsDefault,
            ("sequencer.reverse_clips", Some("bars")) => AppCommand::ReverseClips(true),
            ("sequencer.reverse_clips", Some("starts")) => AppCommand::ReverseClips(false),
            ("sequencer.scale_tempo", Some(arg)) => {
                return ScaleStep::from_arg(arg).map(AppCommand::ScaleTempo);
            }
            ("sequencer.chop_clips", Some(arg)) => {
                return ChopStep::from_arg(arg).map(AppCommand::ChopClips);
            }
            ("sequencer.cleanup_automation", Some(arg)) => {
                return ThinLevel::from_id(arg).map(AppCommand::CleanupAutomation);
            }
            ("sequencer.automation_into_clip", None) => AppCommand::AutomationIntoClip,
            ("sequencer.clear_param_lanes", None) => AppCommand::ClearParamLanes,
            ("sequencer.audio_normalise", None) => AppCommand::AudioNormalise,
            ("sequencer.audio_normalise_to", Some(arg)) => {
                return NormaliseTarget::from_arg(arg).map(AppCommand::AudioNormaliseTo);
            }
            ("sequencer.audio_strip_silence", None) => AppCommand::AudioStripSilence,
            ("sequencer.audio_quantize", None) => AppCommand::AudioQuantize,
            ("sequencer.audio_warp", None) => AppCommand::AudioWarp,
            ("sequencer.audio_warp_mode", Some(arg)) => {
                return WarpMode::from_id(arg).map(AppCommand::AudioWarpMode);
            }
            ("sequencer.audio_warp_tempo", None) => AppCommand::AudioWarpTempo,
            ("sequencer.audio_warp_bars", Some(arg)) => {
                return arg
                    .parse()
                    .ok()
                    .filter(|b| [1, 2, 4, 8, 16].contains(b))
                    .map(AppCommand::AudioWarpBars);
            }
            ("sequencer.audio_warp_panel", None) => AppCommand::AudioWarpPanel,
            ("sequencer.audio_to_notes", None) => AppCommand::AudioToNotes,
            ("sequencer.audio_transpose", Some(arg)) => {
                return TransposeStep::from_arg(arg).map(AppCommand::AudioTranspose);
            }
            ("sequencer.audio_gain", Some(arg)) => {
                return GainStep::from_arg(arg).map(AppCommand::AudioGain);
            }
            ("sequencer.audio_fade_shape", Some(arg)) => {
                return FadeCurve::from_id(arg).map(AppCommand::AudioFadeShape);
            }
            ("sequencer.audio_crossfade", Some("off")) => AppCommand::AudioCrossfade(None),
            ("sequencer.audio_crossfade", Some(arg)) => {
                return FadeCurve::from_id(arg).map(|c| AppCommand::AudioCrossfade(Some(c)));
            }
            ("sequencer.audio_fades", Some("declick")) => AppCommand::AudioFades(true),
            ("sequencer.audio_fades", Some("clear")) => AppCommand::AudioFades(false),
            ("sequencer.audio_envelope_clear", None) => AppCommand::AudioClearEnvelope,
            ("audio.settings", None) => AppCommand::AudioSettings,
            ("options.audio_setup", None) => AppCommand::AudioSetup,
            ("options.plugin_manager", None) => AppCommand::PluginManager,
            ("audio.plugins", None) => AppCommand::PluginSettings,
            ("audio.rescan_midi", None) => AppCommand::RescanMidi,
            ("audio.restart", None) => AppCommand::RestartAudio,
            ("help.export_diagnostics", None) => AppCommand::ExportDiagnostics,
            ("help.guided_tour", None) => AppCommand::GuidedTour,
            ("help.first_beat_tour", None) => AppCommand::FirstBeatTour,
            ("help.hover_help", None) => AppCommand::HelpMode,
            ("help.keyboard_shortcuts", None) => AppCommand::KeyboardShortcuts,
            ("help.manual", None) => AppCommand::Manual,
            ("help.documentation", None) => AppCommand::Documentation,
            ("help.report_issue", None) => AppCommand::ReportIssue,
            ("help.check_for_updates", None) => AppCommand::CheckForUpdates,
            ("help.assistant_send_log", None) => AppCommand::AssistantSendLog,
            ("help.about", None) => AppCommand::About,
            ("view.theme", Some(a)) => AppCommand::SetTheme(ThemeChoice::from_id(a)?),
            ("view.next_theme", None) => AppCommand::NextTheme,
            ("view.theme_manager", None) => AppCommand::ThemeManager,
            ("view.app_zoom", Some(a)) => AppCommand::AppZoom(ZoomChange::from_arg(a)?),
            ("view.focus_window", Some("main")) => AppCommand::FocusWindow(WindowKind::Main),
            ("view.focus_window", Some("rack")) => AppCommand::FocusWindow(WindowKind::Rack),
            ("view.focus_window", Some("mixer")) => AppCommand::FocusWindow(WindowKind::Console),
            ("window.new_song", None) => AppCommand::NewSongWindow,
            ("window.open_song", None) => AppCommand::OpenSongWindow,
            ("window.close_song", None) => AppCommand::CloseSongWindow,
            ("window.next_song", None) => AppCommand::NextSong,
            ("window.previous_song", None) => AppCommand::PreviousSong,
            ("window.song", Some(n)) => {
                AppCommand::ActivateSong(SONG_ARGS.iter().position(|a| *a == n)?)
            }
            _ => return None,
        })
    }

    /// The shortcut text of this command in `keymap`, if it has a command id and a binding.
    pub fn shortcut_text(&self, keymap: &Keymap) -> Option<String> {
        let (id, arg) = self.command_id()?;
        keymap.shortcut_text(id, arg)
    }
}

/// The text of a menu shortcut as a native macOS accelerator (`Cmd+Shift+S` becomes
/// `CmdOrCtrl+Shift+S`, `Opt` becomes `Alt`); only chords that start with the primary
/// modifier get one (Tab, F-keys and the like stay with the window).
pub fn native_accelerator_text(shortcut: &str) -> Option<String> {
    let rest = shortcut.strip_prefix("Cmd+")?;
    Some(format!("CmdOrCtrl+{}", rest.replace("Opt+", "Alt+")))
}

/// The tempo Edit ▸ Scale Tempo gives the selected clips, as a share of what it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleStep {
    /// 200 %: twice as fast.
    Double,
    /// 50 %: half as fast.
    Halve,
    /// 150 %.
    ThreeHalves,
    /// 125 %.
    FiveQuarters,
    /// 75 %.
    ThreeQuarters,
    /// Any percentage, typed in a panel.
    Other,
}

impl ScaleStep {
    /// Every step, in menu order.
    pub const ALL: [ScaleStep; 6] = [
        ScaleStep::Double,
        ScaleStep::Halve,
        ScaleStep::ThreeHalves,
        ScaleStep::FiveQuarters,
        ScaleStep::ThreeQuarters,
        ScaleStep::Other,
    ];

    /// The registry argument of `sequencer.scale_tempo`.
    pub fn arg(self) -> &'static str {
        match self {
            ScaleStep::Double => "double",
            ScaleStep::Halve => "halve",
            ScaleStep::ThreeHalves => "150",
            ScaleStep::FiveQuarters => "125",
            ScaleStep::ThreeQuarters => "75",
            ScaleStep::Other => "dialog",
        }
    }

    /// The step of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.arg() == arg)
    }

    /// The menu text.
    pub fn label(self) -> &'static str {
        match self {
            ScaleStep::Double => "Double (200 %)",
            ScaleStep::Halve => "Halve (50 %)",
            ScaleStep::ThreeHalves => "150 %",
            ScaleStep::FiveQuarters => "125 %",
            ScaleStep::ThreeQuarters => "75 %",
            ScaleStep::Other => "Other\u{2026}",
        }
    }
}

/// The level Edit ▸ Normalise To brings the selected audio clips to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormaliseTarget {
    /// Peak at -1 dBFS.
    Peak,
    /// RMS at -18 dBFS.
    Rms,
    /// Integrated loudness at -23 LUFS (broadcast).
    Broadcast,
    /// Integrated loudness at -14 LUFS (streaming).
    Streaming,
}

impl NormaliseTarget {
    /// Every target, in menu order.
    pub const ALL: [NormaliseTarget; 4] = [
        NormaliseTarget::Peak,
        NormaliseTarget::Rms,
        NormaliseTarget::Broadcast,
        NormaliseTarget::Streaming,
    ];

    /// The registry argument of `sequencer.audio_normalise`.
    pub fn arg(self) -> &'static str {
        match self {
            NormaliseTarget::Peak => "peak-1",
            NormaliseTarget::Rms => "rms-18",
            NormaliseTarget::Broadcast => "lufs-23",
            NormaliseTarget::Streaming => "lufs-14",
        }
    }

    /// The target of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.arg() == arg)
    }

    /// The menu text.
    pub fn label(self) -> &'static str {
        match self {
            NormaliseTarget::Peak => "Peak -1 dBFS",
            NormaliseTarget::Rms => "RMS -18 dBFS",
            NormaliseTarget::Broadcast => "Loudness -23 LUFS",
            NormaliseTarget::Streaming => "Loudness -14 LUFS",
        }
    }

    /// What to measure and where to put it.
    pub fn params(self) -> atomik_model::NormaliseParams {
        use atomik_model::{NormaliseMode, NormaliseParams};
        let (mode, target_db) = match self {
            NormaliseTarget::Peak => (NormaliseMode::Peak, -1.0),
            NormaliseTarget::Rms => (NormaliseMode::Rms, -18.0),
            NormaliseTarget::Broadcast => (NormaliseMode::Loudness, -23.0),
            NormaliseTarget::Streaming => (NormaliseMode::Loudness, -14.0),
        };
        NormaliseParams { target_db, mode }
    }
}

/// How Track > Rumble Maker makes the tail of the rumble.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RumbleChoice {
    /// A trimmed chunk of the kick's tail, repeated with crossfades.
    Tail,
    /// The kick through a long reverb, low-passed to the sub band.
    Reverb,
}

impl RumbleChoice {
    /// Every choice, in menu order.
    pub const ALL: [RumbleChoice; 2] = [RumbleChoice::Tail, RumbleChoice::Reverb];

    /// The registry argument of `sequencer.rumble_maker`.
    pub fn arg(self) -> &'static str {
        match self {
            RumbleChoice::Tail => "tail",
            RumbleChoice::Reverb => "reverb",
        }
    }

    /// The choice of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.arg() == arg)
    }

    /// The menu text.
    pub fn label(self) -> &'static str {
        match self {
            RumbleChoice::Tail => "Tail Repeat",
            RumbleChoice::Reverb => "Reverb Tail",
        }
    }

    /// The way the rumble is made.
    pub fn mode(self) -> atomik_dsp::rumble::RumbleMode {
        match self {
            RumbleChoice::Tail => atomik_dsp::rumble::RumbleMode::TailRepeat,
            RumbleChoice::Reverb => atomik_dsp::rumble::RumbleMode::Reverb,
        }
    }
}

/// The length of the swell Track > Reverse Reverb Print makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwellLength {
    /// Half a second.
    Half,
    /// One second.
    One,
    /// Two seconds.
    Two,
    /// Four seconds.
    Four,
    /// Eight seconds.
    Eight,
}

impl SwellLength {
    /// Every length, in menu order.
    pub const ALL: [SwellLength; 5] = [
        SwellLength::Half,
        SwellLength::One,
        SwellLength::Two,
        SwellLength::Four,
        SwellLength::Eight,
    ];

    /// The registry argument of `sequencer.reverse_reverb_print`: the seconds.
    pub fn arg(self) -> &'static str {
        match self {
            SwellLength::Half => "0.5",
            SwellLength::One => "1",
            SwellLength::Two => "2",
            SwellLength::Four => "4",
            SwellLength::Eight => "8",
        }
    }

    /// The length of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.arg() == arg)
    }

    /// The menu text.
    pub fn label(self) -> &'static str {
        match self {
            SwellLength::Half => "0.5 s",
            SwellLength::One => "1 s",
            SwellLength::Two => "2 s",
            SwellLength::Four => "4 s",
            SwellLength::Eight => "8 s",
        }
    }

    /// The length in seconds.
    pub fn seconds(self) -> f32 {
        match self {
            SwellLength::Half => 0.5,
            SwellLength::One => 1.0,
            SwellLength::Two => 2.0,
            SwellLength::Four => 4.0,
            SwellLength::Eight => 8.0,
        }
    }
}

/// The length of the pieces Edit ▸ Chop Clips To cuts the selected clips into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChopStep {
    /// A bar.
    Bar,
    /// Half a bar.
    HalfBar,
    /// A beat.
    Beat,
    /// An eighth of a whole note (half a beat in x/4).
    Eighth,
    /// A sixteenth of a whole note.
    Sixteenth,
}

impl ChopStep {
    /// Every step, in menu order.
    pub const ALL: [ChopStep; 5] = [
        ChopStep::Bar,
        ChopStep::HalfBar,
        ChopStep::Beat,
        ChopStep::Eighth,
        ChopStep::Sixteenth,
    ];

    /// The registry argument of `sequencer.chop_clips`.
    pub fn arg(self) -> &'static str {
        match self {
            ChopStep::Bar => "bar",
            ChopStep::HalfBar => "half_bar",
            ChopStep::Beat => "beat",
            ChopStep::Eighth => "eighth",
            ChopStep::Sixteenth => "sixteenth",
        }
    }

    /// The step of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.arg() == arg)
    }

    /// The menu text.
    pub fn label(self) -> &'static str {
        match self {
            ChopStep::Bar => "Bar",
            ChopStep::HalfBar => "Half Bar",
            ChopStep::Beat => "Beat",
            ChopStep::Eighth => "1/8 Note",
            ChopStep::Sixteenth => "1/16 Note",
        }
    }
}

/// What Audio ▸ Clip Gain does to the gain of the selected audio clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GainStep {
    /// 1 dB louder.
    Up,
    /// 1 dB quieter.
    Down,
    /// Back to 0 dB.
    Reset,
}

impl GainStep {
    /// The registry argument of `sequencer.audio_gain`.
    pub fn arg(self) -> &'static str {
        match self {
            GainStep::Up => "up",
            GainStep::Down => "down",
            GainStep::Reset => "reset",
        }
    }

    /// The step of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg {
            "up" => Some(GainStep::Up),
            "down" => Some(GainStep::Down),
            "reset" => Some(GainStep::Reset),
            _ => None,
        }
    }
}

/// What Audio ▸ Transpose does to the pitch of the selected audio clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransposeStep {
    /// A semitone up.
    Up,
    /// A semitone down.
    Down,
    /// An octave up.
    OctaveUp,
    /// An octave down.
    OctaveDown,
    /// Back to the original pitch.
    Reset,
}

impl TransposeStep {
    /// The registry argument of `sequencer.audio_transpose`.
    pub fn arg(self) -> &'static str {
        match self {
            TransposeStep::Up => "up",
            TransposeStep::Down => "down",
            TransposeStep::OctaveUp => "octave_up",
            TransposeStep::OctaveDown => "octave_down",
            TransposeStep::Reset => "reset",
        }
    }

    /// The step of a registry argument.
    pub fn from_arg(arg: &str) -> Option<Self> {
        [
            TransposeStep::Up,
            TransposeStep::Down,
            TransposeStep::OctaveUp,
            TransposeStep::OctaveDown,
            TransposeStep::Reset,
        ]
        .into_iter()
        .find(|s| s.arg() == arg)
    }
}

/// What the Launcher menu shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LauncherMenu {
    /// The launcher view is shown.
    pub shown: bool,
    /// Record Launches is on.
    pub record: bool,
    /// A scene launch stops the tracks whose slot is empty.
    pub stop_empty: bool,
    /// The song's launch quantize.
    pub quantize: atomik_model::LaunchQuantize,
}

impl Default for LauncherMenu {
    fn default() -> Self {
        Self {
            shown: false,
            record: false,
            stop_empty: true,
            quantize: atomik_model::LaunchQuantize::Bar,
        }
    }
}

/// The word `launcher.quantize` takes for a launch quantize.
pub fn quantize_word(q: atomik_model::LaunchQuantize) -> &'static str {
    use atomik_model::LaunchQuantize as Q;
    match q {
        Q::None => "none",
        Q::Sixteenth => "sixteenth",
        Q::Eighth => "eighth",
        Q::Quarter => "quarter",
        Q::Half => "half",
        Q::Bar => "bar",
        Q::TwoBars => "two_bars",
        Q::FourBars => "four_bars",
    }
}

/// The launch quantize a `launcher.quantize` word names.
pub fn quantize_from_word(word: &str) -> Option<atomik_model::LaunchQuantize> {
    atomik_model::LaunchQuantize::ALL
        .into_iter()
        .find(|q| quantize_word(*q) == word)
}

/// What the menus show as checked or enabled.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuState {
    /// Visible side.
    pub flip: Flip,
    /// Cable visibility.
    pub cables: CableVisibility,
    /// Browser shown.
    pub browser: bool,
    /// File browser panel shown.
    pub file_browser: bool,
    /// Piano Keys strip shown.
    pub piano_keys: bool,
    /// The Track Panel is shown.
    pub track_panel: bool,
    /// The Undo History panel is shown.
    pub history_panel: bool,
    /// Help Mode is on: the Help panel is docked.
    pub help_mode: bool,
    /// What the Launcher menu shows.
    pub launcher: LauncherMenu,
    /// How the rack is sorted.
    pub rack_sort: atomik_model::RackSort,
    /// The rack lays its columns out as one.
    pub single_column: bool,
    /// Undo possible.
    pub can_undo: bool,
    /// Redo possible.
    pub can_redo: bool,
    /// The name of the step Undo runs (`"Move Device"`), when there is one.
    pub undo_label: Option<Cow<'static, str>>,
    /// The name of the step Redo runs.
    pub redo_label: Option<Cow<'static, str>>,
    /// The focused pane has a selection Cut, Copy, Duplicate and Delete can work on.
    pub can_edit: bool,
    /// The clipboard holds something the focused pane can paste.
    pub can_paste: bool,
    /// The rack's selection can be combined into a container.
    pub can_combine: bool,
    /// The rack's selection holds a container that can be uncombined.
    pub can_uncombine: bool,
    /// A Mono Bass with a track is selected: Split Sub works.
    pub can_split_sub: bool,
    /// A track with a console channel is selected and a send/return slot is free: Add Reverb Send
    /// works.
    pub can_reverb_send: bool,
    /// Which quick sidechain items work on the track a command would take.
    pub duck: DuckGate,
    /// The translation lens of the live output.
    pub lens: atomik_engine::LensSettings,
    /// The arrangement area is shown.
    pub song_visible: bool,
    /// The piano roll is open.
    pub piano_roll: bool,
    /// The sample editor is open.
    pub sample_editor: bool,
    /// The step editor is open.
    pub step_editor: bool,
    /// Whether the tab editor is open.
    pub tab_editor: bool,
    /// Whether the chord sheet pane is open.
    pub chord_sheet: bool,
    /// Whether the chord trainer pane is open.
    pub chord_trainer: bool,
    /// The slice editor is open.
    pub slice_editor: bool,
    /// Playing.
    pub playing: bool,
    /// Recording.
    pub recording: bool,
    /// The song loop is on.
    pub loop_enabled: bool,
    /// The metronome is on.
    pub metronome: bool,
    /// A take also creates the lanes of the parameters moved during it.
    pub auto_lanes: bool,
    /// A take also records parameter moves into the parameter lanes of its clips.
    pub clip_params: bool,
    /// How those moves are written.
    pub clip_param_mode: atomik_model::WriteMode,
    /// The pre-count (the count-in of a recording) is on.
    pub pre_count: bool,
    /// The practice speed in percent.
    pub practice_speed: u16,
    /// The practice count-in in bars.
    pub practice_count_in: u8,
    /// The speed trainer is on.
    pub practice_trainer: bool,
    /// Listen and grade is on.
    pub practice_listen: bool,
    /// MIDI clock is being sent.
    pub clock_out: bool,
    /// The clock is sent while the transport is stopped too.
    pub clock_while_stopped: bool,
    /// The transport follows a MIDI clock.
    pub follow_clock: bool,
    /// A followed clock gives only its tempo.
    pub follow_tempo_only: bool,
    /// How tightly the song is held to a followed clock.
    pub clock_lock: ClockLock,
    /// The project's sample rate in Hz.
    pub sample_rate: u32,
    /// The resolution of the MIDI files File > Export MIDI writes.
    pub midi_resolution: MidiResolution,
    /// Import MIDI as Song detects the chords of the notes.
    pub midi_chords: bool,
    /// The host inputs the project asks for.
    pub input_channels: u16,
    /// The host outputs the project asks for.
    pub output_channels: u16,
    /// Input quantize for recording.
    pub quantize: InputQuantize,
    /// The console shows in the lower pane.
    pub console: bool,
    /// The console is maximised over the rack.
    pub console_maximised: bool,
    /// Delay compensation is on (document switch).
    pub compensation: bool,
    /// Return alignment is on (document switch).
    pub align_returns: bool,
    /// Send follow is on (document switch).
    pub send_follow: bool,
    /// Link faders is on (a level of a strip in a VCA group moves the group's levels).
    pub link_faders: bool,
    /// The console links are drawn as cables.
    pub console_links: bool,
    /// The devices' name plates show their CPU load.
    pub cpu_meters: bool,
    /// The Big Meter shows over the rack.
    pub big_meter: bool,
    /// The Big Meter is in a window of its own.
    pub big_meter_detached: bool,
    /// The webcam controller is on.
    pub camera: bool,
    /// The camera preview box is switched on.
    pub camera_preview: bool,
    /// The arrangement shows the tempo lane.
    pub tempo_lane: bool,
    /// The arrangement shows the energy lane.
    pub energy_lane: bool,
    /// The arrangement shows the key lane.
    pub key_lane: bool,
    /// The arrangement shows the chord lane.
    pub chord_lane: bool,
    /// The arrangement shows the video row (when the song has a film).
    pub video_row: bool,
    /// The arrangement shows the marker strip.
    pub marker_strip: bool,
    /// The arrangement shows the song overview strip.
    pub song_overview: bool,
    /// The arrangement shows two panes.
    pub split_arrangement: bool,
    /// The arrangement shows the inspector strip.
    pub inspector: bool,
    /// The arrangement shows the marker list.
    pub marker_list: bool,
    /// The rack navigator is on.
    pub rack_navigator: bool,
    /// The rack is shown.
    pub rack: bool,
    /// The rack is in a window of its own.
    pub rack_detached: bool,
    /// The console is in a window of its own.
    pub console_detached: bool,
    /// The file browser is in a window of its own.
    pub browser_detached: bool,
    /// The Spectrum EQ window is open.
    pub spectrum_eq: bool,
    /// The Video window is open.
    pub video_window: bool,
    /// The Recording Meter window is open.
    pub recording_meter: bool,
    /// The Video window shows its overlay (timecode, frame number).
    pub video_overlay: bool,
    /// The Assistant pane shows (docked or in its window).
    pub assistant: bool,
    /// The Assistant pane is in a window of its own.
    pub assistant_detached: bool,
    /// The fretboard strip shows under the Tab Editor staff or in its window.
    pub fretboard: bool,
    /// The fretboard is in a window of its own.
    pub fretboard_detached: bool,
    /// The fretboard is mirrored for a left-handed player.
    pub fretboard_left_handed: bool,
    /// What the fretboard dots say.
    pub fretboard_labels: atomik_ui::FretLabels,
    /// The fretboard shows the voicing of the chord at the playhead.
    pub fretboard_voicing: bool,
    /// The sequencer-only layout (F7) is active.
    pub sequencer_only: bool,
    /// An editor (piano roll, sample, step, slice, ...) is open.
    pub editor: bool,
    /// A project archive is being written or unpacked (File > Cancel Project Archive is
    /// available).
    pub archive_busy: bool,
    /// FFmpeg is being looked for or a film is being prepared (File > Video > Cancel Video Job
    /// is available).
    pub video_busy: bool,
    /// The song has a video (File > Video > Remove, Relink, Move and Trim are available).
    pub video_clip: bool,
    /// The song's film has its audio imported (File > Video > Keep Audio with Video is available).
    pub video_audio: bool,
    /// That audio follows the film.
    pub video_audio_keep: bool,
    /// Import Video imports the film's audio too.
    pub video_import_audio: bool,
    /// The song's video file is not where the project says (the viewer cannot show it until
    /// it is relinked).
    pub video_missing: bool,
    /// Collect Files or Move Project is copying audio on its worker (File > Cancel Collect or
    /// Move is available).
    pub collect_busy: bool,
    /// A default song is chosen (File > New from Template > Reset Default Song is available).
    pub default_song: bool,
    /// A note clip is selected or open (File > Export MIDI Clip is available).
    pub midi_clip: bool,
    /// A note track is selected (File > Export MIDI Track is available).
    pub midi_track: bool,
    /// The song has a note track (File > Export MIDI Song is available).
    pub midi_song: bool,
    /// The song has notes to write as tab (File > Export Tab as MusicXML and as Text are available).
    pub tab_export: bool,
    /// The song has a chord sheet (File > Export Chord Sheet as Text is available).
    pub sheet_export: bool,
    /// The song can be exported as audio: it has a length and no export runs (File > Export Song
    /// as Audio File is available).
    pub export_song: bool,
    /// The loop can be exported as audio: its locators are apart and no export runs (File >
    /// Export Loop as Audio File is available).
    pub export_loop: bool,
    /// A time range is selected on the lanes and no export runs (File > Export Selection as
    /// Audio File is available).
    pub export_selection: bool,
    /// The console has strips and no export runs (File > Export Stems as Audio Files is
    /// available).
    pub export_stems: bool,
    /// The song has a film that can be exported with the mix: its file is there, FFmpeg can be
    /// used and no export runs (File > Export > Film with Mix is available).
    pub export_film: bool,
    /// What the selected tracks and folder allow (the Track menu).
    pub org: OrgMenu,
    /// What the selected note lane allows (the lane items of the Track menu).
    pub lane: LaneMenu,
    /// What the selected audio clips allow (the audio items of the Edit and Audio menus).
    pub audio: AudioMenu,
    /// What the selected strips allow for VCA groups (the Mixer menu).
    pub vca: VcaMenu,
    /// What the selected strips allow for polarity and insert bypass (the Mixer menu).
    pub strip: StripMenu,
    /// What the mixer snapshots allow (the Mixer menu).
    pub snapshots: SnapshotMenu,
    /// What the reference tracks allow (the Mixer menu).
    pub reference: ReferenceMenu,
    /// What MIDI Learn and the mappings allow (the Mixer menu).
    pub midi: MidiMenu,
    /// What the selected tracks and clips allow for freezing and bouncing (the Track menu).
    pub freeze: FreezeMenu,
    /// Automation follows the selection (the View menu item is checked).
    pub follow_selection: bool,
    /// The colour theme in use (the View ▸ Theme item that is checked).
    pub theme: ThemeChoice,
    /// The application zoom in percent (the View ▸ Application Zoom item that is checked).
    pub app_zoom: u16,
}

/// What the Mixer menu needs to know for MIDI Learn and the mappings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MidiMenu {
    /// MIDI Learn mode is on (the item is checked).
    pub learning: bool,
    /// The project has mappings: export and clear work.
    pub has_maps: bool,
    /// A control surface is set up: Lock Surfaces works.
    pub surfaces: bool,
    /// At least one surface is locked to a device (the item is checked).
    pub locked: bool,
}

/// What the Mixer menu needs to know to store, recall, compare and delete mixer snapshots.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SnapshotMenu {
    /// Fewer than the most snapshots: Store Snapshot works.
    pub can_store: bool,
    /// A snapshot is current and the mix differs from it: Update Snapshot works.
    pub can_update: bool,
    /// A snapshot is current: Recall Snapshot works.
    pub can_recall: bool,
    /// There are snapshots: Recall Next and Previous work.
    pub can_cycle: bool,
    /// There are snapshots: Compare A/B works.
    pub can_compare: bool,
    /// A compare is on: End Compare works.
    pub comparing: bool,
    /// A snapshot is current: Delete Snapshot works.
    pub can_delete: bool,
    /// Another snapshot exists and the current one is not being compared or morphed: the Morph
    /// items work.
    pub can_morph: bool,
    /// A snapshot is current and no compare is on: Snapshot Includes Effects works.
    pub can_effects: bool,
    /// The current snapshot holds the effect parameters (Snapshot Includes Effects is ticked).
    pub effects: bool,
    /// The morph time in seconds (one of [`MORPH_TIME_ARGS`]).
    pub morph_seconds: u8,
}

/// What the Mixer menu needs to know to flip the polarity and bypass the inserts of strips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StripMenu {
    /// Some channel or bus is selected: Toggle Polarity works.
    pub can_polarity: bool,
    /// A selected strip has an insert effect that can be bypassed: Bypass All Inserts works.
    pub can_bypass: bool,
    /// Some channel or bus is selected: Copy Channel Settings works.
    pub can_copy_settings: bool,
    /// Settings were copied and a strip is selected: Paste Channel Settings works.
    pub can_paste_settings: bool,
    /// Some channel or bus is selected: Reset Channel works.
    pub can_reset: bool,
    /// A selected strip has an insert chain: Clear Inserts works.
    pub can_clear_inserts: bool,
    /// Two or more channels are selected: Sort Selected works.
    pub can_sort: bool,
    /// The ballistics the strip meters show (Meter Mode).
    pub meter_mode: MeterMode,
}

/// What the Reference submenu of the Mixer menu needs to know.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReferenceMenu {
    /// How many reference tracks the song lists.
    pub count: u8,
    /// The selected one (an index).
    pub selected: u8,
    /// The reference is what is heard.
    pub listening: bool,
    /// The level match is on.
    pub level_match: bool,
    /// The selected reference has a start of its own (it does not follow the playhead).
    pub has_cue: bool,
    /// The band solo.
    pub band: ReferenceBand,
    /// The stereo solo.
    pub solo: ReferenceSolo,
}

/// The labels of the Select Reference Track submenu.
const REFERENCE_LABELS: [&str; 16] = [
    "Reference 1",
    "Reference 2",
    "Reference 3",
    "Reference 4",
    "Reference 5",
    "Reference 6",
    "Reference 7",
    "Reference 8",
    "Reference 9",
    "Reference 10",
    "Reference 11",
    "Reference 12",
    "Reference 13",
    "Reference 14",
    "Reference 15",
    "Reference 16",
];

/// What a Copy Channel Settings takes from the strip: everything, or one section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsSection {
    /// Every section.
    All,
    /// Fader, pan, width and input trim.
    Levels,
    /// Mute and solo.
    Mutes,
    /// The sends.
    Sends,
    /// The insert chain and the strip's insert switches.
    Inserts,
}

impl SettingsSection {
    /// The model scope of the section.
    pub fn scope(self) -> atomik_model::SnapshotScope {
        use atomik_model::SnapshotScope as S;
        match self {
            Self::All => S::ALL,
            Self::Levels => S::LEVELS,
            Self::Mutes => S::MUTES,
            Self::Sends => S::SENDS,
            Self::Inserts => S::INSERTS,
        }
    }

    /// The registry id of the command that copies the section.
    pub fn command_id(self) -> &'static str {
        match self {
            Self::All => "mixer.copy_settings",
            Self::Levels => "mixer.copy_settings_levels",
            Self::Mutes => "mixer.copy_settings_mutes",
            Self::Sends => "mixer.copy_settings_sends",
            Self::Inserts => "mixer.copy_settings_inserts",
        }
    }

    /// The section a registry id copies.
    pub fn from_command_id(id: &str) -> Option<Self> {
        [
            Self::All,
            Self::Levels,
            Self::Mutes,
            Self::Sends,
            Self::Inserts,
        ]
        .into_iter()
        .find(|s| s.command_id() == id)
    }
}

/// What the Mixer menu needs to know to make, fill, empty and delete VCA groups.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VcaMenu {
    /// Some channel or bus is selected: Create VCA from Selection works.
    pub can_create: bool,
    /// Some strip is selected and a group exists: Add to VCA works.
    pub can_add: bool,
    /// A selected strip is in a group: Remove from VCA works.
    pub can_remove: bool,
    /// A group exists: Delete VCA works (on the selected strips' groups, or the last one).
    pub can_delete: bool,
    /// A group with members exists (on the selected strips, or the last one): Route Group to New
    /// Bus works.
    pub can_route: bool,
    /// A group plays into a bus (one of the selected strips', or any): Stop Routing Group works.
    pub can_unroute: bool,
    /// Two groups exist: Nest Group in Group works.
    pub can_nest: bool,
    /// A group is inside another one (one of the selected strips', or any): Take Group Out of
    /// Group works.
    pub can_unnest: bool,
    /// A track folder is selected and no group follows it yet: Create VCA from Folder works.
    pub can_folder: bool,
    /// A track folder with a channel is selected: Route Folder to Bus works.
    pub can_route_folder: bool,
    /// The selected track folder plays into a bus: Stop Routing Folder works.
    pub can_unroute_folder: bool,
}

/// Which quick sidechain items of the Track menu can be chosen now.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DuckGate {
    /// A track is selected and another track exists to duck from (Duck from).
    pub can_duck: bool,
    /// A track is selected that has no gentle pump yet (Gentle Pump).
    pub can_pump: bool,
    /// The selected track has a ducker or a gentle pump (Remove Ducking).
    pub has_ducking: bool,
}

/// What the Track menu and the context menus need to know to freeze, unfreeze and bounce.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FreezeMenu {
    /// A selected track can be frozen: it has clips and a channel, is not frozen, and no render
    /// runs.
    pub can_freeze: bool,
    /// A selected track is frozen.
    pub can_unfreeze: bool,
    /// A selected clip can be bounced (a note or audio clip of an unfrozen track), and no render
    /// runs.
    pub can_bounce: bool,
    /// Strips are selected in the mixer and no render runs (Bounce Channels to Tracks works).
    pub can_bounce_channels: bool,
    /// A selected track plays something in the range to bounce (the range selected on a lane, or
    /// the one between the locators), and no render runs.
    pub can_bounce_range: bool,
    /// A selected track is frozen and no render runs (Re-render Frozen Track works).
    pub can_refreeze: bool,
    /// A render runs or waits (Cancel Freeze works).
    pub busy: bool,
    /// Freezes keep the tail of the chain (the item is checked).
    pub tail: bool,
    /// Freeze Track bakes the channel strip into the render (the item is checked).
    pub strip: bool,
    /// Bounce Channels to Tracks mutes the bounced strips (the item is checked).
    pub mute_channels: bool,
    /// A selected track has players above its instrument (the player stack items work).
    pub players: bool,
    /// Every selected stack's track records Direct (the item is checked).
    pub direct_record: bool,
    /// Every player of the selected stacks is folded.
    pub players_folded: bool,
    /// Every player of the selected stacks is bypassed.
    pub players_bypassed: bool,
    /// A Chord Wheel is selected, or sits in the stack of a selected track (its commands work).
    pub wheel: bool,
}

/// One menu item.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    /// Label (`…` marks items that open a dialog). Most are fixed texts; the recent songs are
    /// named after their files.
    pub label: Cow<'static, str>,
    /// What it does.
    pub command: AppCommand,
    /// Shortcut text derived from the keymap and the OS, e.g. `Ctrl+S` (`Cmd+S` on macOS).
    pub shortcut: Option<String>,
    /// `Some(checked)` for check/radio items.
    pub checked: Option<bool>,
    /// Whether it can be chosen.
    pub enabled: bool,
}

/// A menu entry.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuEntry {
    /// An item.
    Item(MenuItem),
    /// A separator line.
    Separator,
    /// An entry that opens a list of its own (File ▸ Open Recent).
    Submenu(Submenu),
}

/// A submenu: a label and the entries it opens.
#[derive(Debug, Clone, PartialEq)]
pub struct Submenu {
    /// Text of the entry in the menu.
    pub label: &'static str,
    /// The entries, top to bottom.
    pub entries: Vec<MenuEntry>,
}

impl Submenu {
    /// The items (separators skipped).
    pub fn items(&self) -> impl Iterator<Item = &MenuItem> {
        self.entries.iter().flat_map(MenuEntry::items)
    }
}

impl MenuEntry {
    /// The items this entry is or holds: none for a separator, the entry itself for an item,
    /// the items of its entries for a submenu.
    pub fn items(&self) -> Box<dyn Iterator<Item = &MenuItem> + '_> {
        match self {
            MenuEntry::Item(i) => Box::new(std::iter::once(i)),
            MenuEntry::Separator => Box::new(std::iter::empty()),
            MenuEntry::Submenu(s) => Box::new(s.items()),
        }
    }
}

/// The submenu labelled `label` among `entries` or the submenus inside them.
pub fn find_submenu<'a>(entries: &'a [MenuEntry], label: &str) -> Option<&'a Submenu> {
    entries.iter().find_map(|e| match e {
        MenuEntry::Submenu(s) if s.label == label => Some(s),
        MenuEntry::Submenu(s) => find_submenu(&s.entries, label),
        _ => None,
    })
}

/// A top-level menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// Title in the menu bar.
    pub title: &'static str,
    /// Entries, top to bottom.
    pub entries: Vec<MenuEntry>,
}

impl Menu {
    /// The items (separators skipped, the items of submenus included).
    pub fn items(&self) -> impl Iterator<Item = &MenuItem> {
        self.entries.iter().flat_map(MenuEntry::items)
    }
}

/// The menu bar: File, Edit, View, Transport, Mixer, Analyze, Create, Track, Audio, Options, Window,
/// Help. No menu is longer than [`MAX_MENU_ROWS`]: the long ones hold submenus by theme. Shortcut texts come from `keymap`
/// (its OS decides `Ctrl` or `Cmd`); no key is written in this function.
pub fn menus(state: &MenuState, keymap: &Keymap) -> Vec<Menu> {
    menus_with_recent(state, keymap, &[])
}

/// [`menus`], with the File ▸ Open Recent submenu listing `recent` (the label of each song,
/// newest first; at most [`RECENT_ARGS`]'s length are shown).
pub fn menus_with_recent(state: &MenuState, keymap: &Keymap, recent: &[String]) -> Vec<Menu> {
    menus_with_lists(state, keymap, recent, &[])
}

/// [`menus_with_recent`], with the File ▸ New from Template submenu listing `templates` (the name
/// of each template of the templates folder; at most [`TEMPLATE_ARGS`]'s length are shown).
pub fn menus_with_lists(
    state: &MenuState,
    keymap: &Keymap,
    recent: &[String],
    templates: &[String],
) -> Vec<Menu> {
    menus_with_songs(state, keymap, recent, templates, &SongList::default())
}

/// The open songs the Window menu lists: their names in the order they were opened, and the place
/// of the one the menu belongs to.
#[derive(Debug, Clone, Copy, Default)]
pub struct SongList<'a> {
    /// The name of each open song (at most [`SONG_ARGS`]'s length are listed).
    pub names: &'a [String],
    /// The place of the song with the audio in `names`.
    pub current: usize,
    /// The VCA groups of the song the menu belongs to: id and name (at most
    /// [`MAX_NAMED_VCAS`] are listed), for the Mixer menu's items that name a group.
    pub vcas: &'a [(u32, String)],
    /// The output buses of the song the menu belongs to: their place in the console (from 1) and
    /// name (at most [`MAX_NAMED_VCAS`] are listed), for the Mixer menu's Route Folder to Bus
    /// submenu.
    pub buses: &'a [(u32, String)],
    /// The installed ARA plugins the Edit with ARA Plugin submenu lists, by name (at most
    /// [`ARA_EDIT_ARGS`]'s length are listed). Empty leaves a dimmed item.
    pub ara_plugins: &'a [String],
    /// The export presets of the File menu's Export for submenu: the label of each and whether it
    /// can be used now (a preset that needs FFmpeg cannot without it); at most
    /// [`EXPORT_FOR_ARGS`]'s length are listed. Empty lists the built-in presets.
    pub presets: &'a [(String, bool)],
}

/// The most rows (separators and submenu entries included) a top-level menu has.
pub const MAX_MENU_ROWS: usize = 30;

/// Most groups the Mixer menu's Add to Group and Delete Group submenus list (and buses its Route
/// Folder to Bus submenu).
pub const MAX_NAMED_VCAS: usize = 32;

/// [`menus_with_lists`], with the Window menu listing the open songs `songs`.
pub fn menus_with_songs(
    state: &MenuState,
    keymap: &Keymap,
    recent: &[String],
    templates: &[String],
    songs: &SongList<'_>,
) -> Vec<Menu> {
    let mut menus = menus_in_english(state, keymap, recent, templates, songs);
    if atomik_ui::i18n::language() != atomik_ui::Lang::English {
        for menu in &mut menus {
            menu.title = atomik_ui::i18n::t(menu.title);
            localise_entries(&mut menu.entries);
        }
    }
    menus
}

/// The labels of `entries` in the language in use: the fixed texts are looked up, the names of
/// songs, templates and tracks (owned texts) are left as they are.
fn localise_entries(entries: &mut [MenuEntry]) {
    for entry in entries {
        match entry {
            MenuEntry::Item(item) => {
                if let Cow::Borrowed(label) = item.label {
                    item.label = Cow::Borrowed(atomik_ui::i18n::t(label));
                }
            }
            MenuEntry::Submenu(sub) => {
                sub.label = atomik_ui::i18n::t(sub.label);
                localise_entries(&mut sub.entries);
            }
            MenuEntry::Separator => {}
        }
    }
}

fn menus_in_english(
    state: &MenuState,
    keymap: &Keymap,
    recent: &[String],
    templates: &[String],
    songs: &SongList<'_>,
) -> Vec<Menu> {
    let make = |label: &'static str, command: AppCommand, checked, enabled| {
        MenuEntry::Item(MenuItem {
            label: Cow::Borrowed(label),
            command,
            shortcut: command.shortcut_text(keymap),
            checked,
            enabled,
        })
    };
    // Undo and Redo name the step they run ("Undo Move Device").
    let step = |verb: &'static str, label: Option<&str>, command: AppCommand, enabled| {
        let text = match label {
            Some(l) if enabled => Cow::Owned(format!(
                "{} {}",
                atomik_ui::i18n::t(verb),
                atomik_ui::i18n::t(l)
            )),
            _ => Cow::Borrowed(verb),
        };
        MenuEntry::Item(MenuItem {
            label: text,
            command,
            shortcut: command.shortcut_text(keymap),
            checked: None,
            enabled,
        })
    };
    let item = |label, command| make(label, command, None, true);
    let check = |label, command, checked| make(label, command, Some(checked), true);
    let enabled = |label, command, enabled| make(label, command, None, enabled);
    let cables = |label, v: CableVisibility| check(label, AppCommand::Cables(v), state.cables == v);
    let quantize =
        |label, q: InputQuantize| check(label, AppCommand::Quantize(q), state.quantize == q);
    let lock =
        |label, l: ClockLock| check(label, AppCommand::SetClockLock(l), state.clock_lock == l);
    let transport = AppCommand::Transport;
    let open_recent = MenuEntry::Submenu(Submenu {
        label: "Open Recent",
        entries: recent
            .iter()
            .take(RECENT_ARGS.len())
            .enumerate()
            .map(|(i, name)| {
                MenuEntry::Item(MenuItem {
                    label: Cow::Owned(name.clone()),
                    command: AppCommand::OpenRecent(i),
                    shortcut: None,
                    checked: None,
                    enabled: true,
                })
            })
            .chain([
                MenuEntry::Separator,
                enabled("Clear Menu", AppCommand::ClearRecent, !recent.is_empty()),
            ])
            .collect(),
    });
    let new_template = MenuEntry::Submenu(Submenu {
        label: "New from Template",
        entries: templates
            .iter()
            .take(TEMPLATE_ARGS.len())
            .enumerate()
            .map(|(i, name)| {
                MenuEntry::Item(MenuItem {
                    label: Cow::Owned(name.clone()),
                    command: AppCommand::NewFromTemplate(i),
                    shortcut: None,
                    checked: None,
                    enabled: true,
                })
            })
            .chain(if templates.is_empty() {
                None
            } else {
                Some(MenuEntry::Separator)
            })
            .chain([
                item("Save as Template", AppCommand::SaveAsTemplate),
                item("Show Template Folder", AppCommand::ShowTemplateFolder),
                MenuEntry::Separator,
                item("Use Song as Default Song", AppCommand::SetDefaultSong),
                enabled(
                    "Reset Default Song",
                    AppCommand::ResetDefaultSong,
                    state.default_song,
                ),
            ])
            .collect(),
    });
    // The presets of Export for: the shell's list, else the built-in ones (usable when a song can
    // be exported at all).
    let preset_rows: Vec<(String, bool)> = if songs.presets.is_empty() {
        crate::export_presets::builtin()
            .into_iter()
            .map(|p| (p.name, state.export_song))
            .collect()
    } else {
        songs.presets.to_vec()
    };
    let export_for = MenuEntry::Submenu(Submenu {
        label: "Export for",
        entries: preset_rows
            .iter()
            .take(EXPORT_FOR_ARGS.len())
            .enumerate()
            .map(|(i, (name, usable))| {
                MenuEntry::Item(MenuItem {
                    label: Cow::Owned(name.clone()),
                    command: AppCommand::ExportFor(i),
                    shortcut: None,
                    checked: None,
                    enabled: *usable,
                })
            })
            .collect(),
    });
    let mut menus = vec![
        Menu {
            title: "File",
            entries: vec![
                item("New", AppCommand::New),
                item("Open\u{2026}", AppCommand::Open),
                open_recent,
                new_template,
                item("Close", AppCommand::Close),
                MenuEntry::Separator,
                item("Save", AppCommand::Save),
                item("Save As\u{2026}", AppCommand::SaveAs),
                item("Save Version\u{2026}", AppCommand::SaveVersion),
                item("Versions\u{2026}", AppCommand::Versions),
                item("Restore from Backup\u{2026}", AppCommand::RestoreBackup),
                MenuEntry::Separator,
                item("Song Information\u{2026}", AppCommand::SongInfo),
                MenuEntry::Submenu(Submenu {
                    label: "New at Sample Rate",
                    entries: vec![
                        item("44.1 kHz", AppCommand::NewAtRate(44_100)),
                        item("48 kHz", AppCommand::NewAtRate(48_000)),
                        item("88.2 kHz", AppCommand::NewAtRate(88_200)),
                        item("96 kHz", AppCommand::NewAtRate(96_000)),
                        item("192 kHz", AppCommand::NewAtRate(192_000)),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Convert Sample Rate",
                    entries: vec![
                        check(
                            "44.1 kHz",
                            AppCommand::ConvertRate(44_100),
                            state.sample_rate == 44_100,
                        ),
                        check(
                            "48 kHz",
                            AppCommand::ConvertRate(48_000),
                            state.sample_rate == 48_000,
                        ),
                        check(
                            "88.2 kHz",
                            AppCommand::ConvertRate(88_200),
                            state.sample_rate == 88_200,
                        ),
                        check(
                            "96 kHz",
                            AppCommand::ConvertRate(96_000),
                            state.sample_rate == 96_000,
                        ),
                        check(
                            "192 kHz",
                            AppCommand::ConvertRate(192_000),
                            state.sample_rate == 192_000,
                        ),
                    ],
                }),
                item("Start Screen\u{2026}", AppCommand::StartScreen),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Import",
                    entries: vec![
                        item("Import Audio\u{2026}", AppCommand::ImportAudio),
                        item("Import MIDI\u{2026}", AppCommand::ImportMidi),
                        item("Import MIDI as Song\u{2026}", AppCommand::ImportMidiSong),
                        item(
                            "Import Song from Another DAW\u{2026}",
                            AppCommand::ImportDawSong,
                        ),
                        MenuEntry::Separator,
                        item("Import Tab or Score File\u{2026}", AppCommand::ImportTab),
                        item(
                            "Import Tab or Score as Song\u{2026}",
                            AppCommand::ImportTabSong,
                        ),
                        item("Import Chord Sheet\u{2026}", AppCommand::ImportSheet),
                        MenuEntry::Separator,
                        check(
                            "Detect Chords from Notes",
                            AppCommand::ToggleMidiChords,
                            state.midi_chords,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Export",
                    entries: vec![
                        enabled(
                            "Export Song as Audio File\u{2026}",
                            AppCommand::ExportSongAudio,
                            state.export_song,
                        ),
                        enabled(
                            "Export Loop as Audio File\u{2026}",
                            AppCommand::ExportLoopAudio,
                            state.export_loop,
                        ),
                        enabled(
                            "Export Selection as Audio File\u{2026}",
                            AppCommand::ExportSelectionAudio,
                            state.export_selection,
                        ),
                        enabled(
                            "Export Stems as Audio Files\u{2026}",
                            AppCommand::ExportStems,
                            state.export_stems,
                        ),
                        enabled(
                            "Film with Mix\u{2026}",
                            AppCommand::ExportFilm,
                            state.export_film,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Export MIDI Clip\u{2026}",
                            AppCommand::ExportMidiClip,
                            state.midi_clip,
                        ),
                        enabled(
                            "Export MIDI Track\u{2026}",
                            AppCommand::ExportMidiTrack,
                            state.midi_track,
                        ),
                        enabled(
                            "Export MIDI Song\u{2026}",
                            AppCommand::ExportMidiSong,
                            state.midi_song,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Export Tab as MusicXML\u{2026}",
                            AppCommand::ExportTabMusicXml,
                            state.tab_export,
                        ),
                        enabled(
                            "Export Tab as Text\u{2026}",
                            AppCommand::ExportTabText,
                            state.tab_export,
                        ),
                        enabled(
                            "Export Tab as PDF\u{2026}",
                            AppCommand::ExportTabPdf,
                            state.tab_export,
                        ),
                        enabled(
                            "Export Chord Sheet as Text\u{2026}",
                            AppCommand::ExportSheetText,
                            state.sheet_export,
                        ),
                        enabled(
                            "Export Chord Sheet as PDF\u{2026}",
                            AppCommand::ExportSheetPdf,
                            state.sheet_export,
                        ),
                        MenuEntry::Separator,
                        MenuEntry::Submenu(Submenu {
                            label: "MIDI Export Resolution",
                            entries: vec![
                                check(
                                    "15360 per quarter (native)",
                                    AppCommand::SetMidiResolution(MidiResolution::Native),
                                    state.midi_resolution == MidiResolution::Native,
                                ),
                                check(
                                    "960 per quarter",
                                    AppCommand::SetMidiResolution(MidiResolution::Ppq960),
                                    state.midi_resolution == MidiResolution::Ppq960,
                                ),
                                check(
                                    "480 per quarter",
                                    AppCommand::SetMidiResolution(MidiResolution::Ppq480),
                                    state.midi_resolution == MidiResolution::Ppq480,
                                ),
                            ],
                        }),
                        MenuEntry::Separator,
                        item("Export Patch\u{2026}", AppCommand::ExportPatch),
                    ],
                }),
                export_for,
                MenuEntry::Submenu(Submenu {
                    label: "Project Files",
                    entries: vec![
                        // Always available: the command looks at the files again and says so
                        // when nothing is missing (a greyed item could not explain itself).
                        item("Relink Missing Audio\u{2026}", AppCommand::RelinkAudio),
                        item("Collect Files\u{2026}", AppCommand::CollectFiles),
                        item("Preview Collect Files", AppCommand::CollectPreview),
                        enabled(
                            "Cancel Collect or Move",
                            AppCommand::CancelCollect,
                            state.collect_busy,
                        ),
                        item("Move Project\u{2026}", AppCommand::MoveProject),
                        MenuEntry::Separator,
                        item("Export Project Archive\u{2026}", AppCommand::ExportArchive),
                        item("Share Project\u{2026}", AppCommand::ShareProject),
                        item("Import Project Archive\u{2026}", AppCommand::ImportArchive),
                        enabled(
                            "Cancel Project Archive",
                            AppCommand::CancelArchive,
                            state.archive_busy,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Video",
                    entries: vec![
                        item("Import Video\u{2026}", AppCommand::ImportVideo),
                        enabled(
                            "Import Video Audio",
                            AppCommand::ImportVideoAudio,
                            state.video_clip,
                        ),
                        check(
                            "Import Audio with Video",
                            AppCommand::ImportVideoWithAudio,
                            state.video_import_audio,
                        ),
                        enabled("Remove Video", AppCommand::RemoveVideo, state.video_clip),
                        enabled(
                            "Relink Video\u{2026}",
                            AppCommand::RelinkVideo,
                            state.video_clip,
                        ),
                        MenuEntry::Separator,
                        make(
                            "Keep Audio with Video",
                            AppCommand::KeepVideoAudio,
                            Some(state.video_audio_keep),
                            state.video_audio,
                        ),
                        enabled(
                            "Move Video to Playhead",
                            AppCommand::MoveVideoToPlayhead,
                            state.video_clip,
                        ),
                        enabled(
                            "Trim Video Start to Playhead",
                            AppCommand::TrimVideoStart,
                            state.video_clip,
                        ),
                        enabled(
                            "Trim Video End to Playhead",
                            AppCommand::TrimVideoEnd,
                            state.video_clip,
                        ),
                        MenuEntry::Separator,
                        check(
                            "Video Overlay",
                            AppCommand::ToggleVideoOverlay,
                            state.video_overlay,
                        ),
                        MenuEntry::Separator,
                        item("Prepare Video\u{2026}", AppCommand::PrepareVideo),
                        item("Check FFmpeg", AppCommand::CheckFfmpeg),
                        enabled(
                            "Cancel Video Job",
                            AppCommand::CancelVideo,
                            state.video_busy,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Stress Test",
                    entries: vec![
                        item("Stress Rack", AppCommand::StressRack),
                        item("Stress Song", AppCommand::StressSong),
                    ],
                }),
                MenuEntry::Separator,
                item("Quit", AppCommand::Quit),
            ],
        },
        Menu {
            title: "Edit",
            entries: vec![
                step(
                    "Undo",
                    state.undo_label.as_deref(),
                    AppCommand::Undo,
                    state.can_undo,
                ),
                step(
                    "Redo",
                    state.redo_label.as_deref(),
                    AppCommand::Redo,
                    state.can_redo,
                ),
                check(
                    "Undo History",
                    AppCommand::ToggleHistory,
                    state.history_panel,
                ),
                MenuEntry::Separator,
                enabled("Cut", AppCommand::Cut, state.can_edit),
                enabled("Copy", AppCommand::Copy, state.can_edit),
                enabled("Paste", AppCommand::Paste, state.can_paste),
                enabled("Duplicate", AppCommand::Duplicate, state.can_edit),
                enabled("Delete", AppCommand::Delete, state.can_edit),
                MenuEntry::Separator,
                item("Select All", AppCommand::SelectAll),
                MenuEntry::Separator,
                item(
                    "Ask Assistant about the Selection",
                    AppCommand::AskAssistantSelection,
                ),
                MenuEntry::Separator,
                enabled("Combine", AppCommand::Combine, state.can_combine),
                enabled("Uncombine", AppCommand::Uncombine, state.can_uncombine),
                enabled("Split Sub", AppCommand::SplitSub, state.can_split_sub),
                MenuEntry::Separator,
                enabled("Quantize", AppCommand::QuantizeApply, state.can_edit),
                item("Quantize Options\u{2026}", AppCommand::QuantizeOptions),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Audio Edits",
                    entries: vec![
                        enabled(
                            "Reverse Audio",
                            AppCommand::AudioReverse,
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Normalise Audio",
                            AppCommand::AudioNormalise,
                            state.audio.can_edit,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Normalise To",
                            entries: NormaliseTarget::ALL
                                .into_iter()
                                .map(|t| {
                                    enabled(
                                        t.label(),
                                        AppCommand::AudioNormaliseTo(t),
                                        state.audio.can_edit,
                                    )
                                })
                                .collect(),
                        }),
                        enabled(
                            "Peak Surgeon\u{2026}",
                            AppCommand::PeakSurgeon,
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Strip Silence\u{2026}",
                            AppCommand::AudioStripSilence,
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Quantize Audio",
                            AppCommand::AudioQuantize,
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Separate Stems\u{2026}",
                            AppCommand::SeparateStems,
                            state.audio.can_edit,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Time and Clips",
                    entries: vec![
                        item("Insert Bars at Locators", AppCommand::InsertBars),
                        item("Remove Bars at Locators", AppCommand::RemoveBars),
                        MenuEntry::Separator,
                        item("Reverse Clips", AppCommand::ReverseClipsDefault),
                        item("Reverse Note Starts", AppCommand::ReverseClips(false)),
                        MenuEntry::Submenu(Submenu {
                            label: "Scale Tempo",
                            entries: ScaleStep::ALL
                                .into_iter()
                                .map(|s| item(s.label(), AppCommand::ScaleTempo(s)))
                                .collect(),
                        }),
                        MenuEntry::Submenu(Submenu {
                            label: "Chop Clips To",
                            entries: ChopStep::ALL
                                .into_iter()
                                .map(|s| item(s.label(), AppCommand::ChopClips(s)))
                                .collect(),
                        }),
                        MenuEntry::Separator,
                        MenuEntry::Submenu(Submenu {
                            label: "Cleanup Automation",
                            entries: ThinLevel::ALL
                                .into_iter()
                                .map(|l| item(l.label(), AppCommand::CleanupAutomation(l)))
                                .collect(),
                        }),
                        item(
                            "Move Automation into Note Clip",
                            AppCommand::AutomationIntoClip,
                        ),
                        item("Clear Clip Parameter Lanes", AppCommand::ClearParamLanes),
                    ],
                }),
            ],
        },
        Menu {
            title: "View",
            entries: vec![
                check(
                    "Back of Rack",
                    AppCommand::ToggleFlip,
                    state.flip == Flip::Back,
                ),
                MenuEntry::Submenu(Submenu {
                    label: "Cables",
                    entries: vec![
                        cables("Cables: Show", CableVisibility::Show),
                        cables("Cables: Hover", CableVisibility::HoverOnly),
                        cables("Cables: Selected", CableVisibility::SelectedOnly),
                        cables("Cables: Hide Auto-routed", CableVisibility::HideAutoRouted),
                        cables("Cables: Hide", CableVisibility::Hide),
                    ],
                }),
                MenuEntry::Separator,
                item("Zoom In", AppCommand::ZoomIn),
                item("Zoom Out", AppCommand::ZoomOut),
                item("Actual Size", AppCommand::ZoomReset),
                MenuEntry::Submenu(Submenu {
                    label: "Application Zoom",
                    entries: crate::keymap_store::ZOOM_STEPS
                        .into_iter()
                        .map(|p| {
                            make(
                                match p {
                                    75 => "75 %",
                                    100 => "100 %",
                                    125 => "125 %",
                                    150 => "150 %",
                                    175 => "175 %",
                                    _ => "200 %",
                                },
                                AppCommand::AppZoom(ZoomChange::To(p)),
                                Some(state.app_zoom == p),
                                true,
                            )
                        })
                        .collect(),
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Theme",
                    entries: ThemeChoice::ALL
                        .into_iter()
                        .map(|t| {
                            make(
                                t.label(),
                                AppCommand::SetTheme(t),
                                Some(state.theme == t),
                                true,
                            )
                        })
                        .chain([
                            MenuEntry::Separator,
                            item("Next Theme", AppCommand::NextTheme),
                            item("Theme Manager\u{2026}", AppCommand::ThemeManager),
                        ])
                        .collect(),
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Panels",
                    entries: vec![
                        check("Device Browser", AppCommand::ToggleBrowser, state.browser),
                        check(
                            "File Browser",
                            AppCommand::ToggleFileBrowser,
                            state.file_browser,
                        ),
                        check(
                            "Detach Browser",
                            AppCommand::DetachBrowser,
                            state.browser_detached,
                        ),
                        check("Assistant", AppCommand::ToggleAssistant, state.assistant),
                        check(
                            "Detach Assistant",
                            AppCommand::DetachAssistant,
                            state.assistant_detached,
                        ),
                        check("Piano Keys", AppCommand::TogglePianoKeys, state.piano_keys),
                        check(
                            "Track Panel",
                            AppCommand::ToggleTrackPanel,
                            state.track_panel,
                        ),
                        check("Rack", AppCommand::ToggleRack, state.rack),
                        check("Detach Rack", AppCommand::DetachRack, state.rack_detached),
                        check(
                            "Detach Mixer",
                            AppCommand::DetachConsole,
                            state.console_detached,
                        ),
                        check(
                            "Spectrum EQ",
                            AppCommand::ToggleSpectrumEq,
                            state.spectrum_eq,
                        ),
                        check("Video", AppCommand::ToggleVideo, state.video_window),
                        check(
                            "Recording Meter",
                            AppCommand::ToggleRecordingMeter,
                            state.recording_meter,
                        ),
                        check("Camera", AppCommand::ToggleCamera, state.camera),
                        check(
                            "Camera Preview",
                            AppCommand::ToggleCameraPreview,
                            state.camera_preview,
                        ),
                        item("Calibrate Camera Twist", AppCommand::CalibrateCamera),
                        check(
                            "Rack Navigator",
                            AppCommand::ToggleRackNavigator,
                            state.rack_navigator,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Rack Sorting",
                            entries: [
                                ("No Grouping", atomik_model::RackSort::Free),
                                ("Rack per Track", atomik_model::RackSort::PerTrack),
                                ("Auto-Group", atomik_model::RackSort::AutoGroup),
                            ]
                            .into_iter()
                            .map(|(label, mode)| {
                                make(
                                    label,
                                    AppCommand::SetRackSort(mode),
                                    Some(state.rack_sort == mode),
                                    true,
                                )
                            })
                            .collect(),
                        }),
                        check(
                            "Single Column",
                            AppCommand::ToggleSingleColumn,
                            state.single_column,
                        ),
                        check(
                            "Sequencer Only",
                            AppCommand::SequencerOnly,
                            state.sequencer_only,
                        ),
                        check("Clip Editor", AppCommand::ToggleEditor, state.editor),
                        check("Inspector", AppCommand::ToggleInspector, state.inspector),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Editors",
                    entries: vec![
                        check("Arrangement", AppCommand::ToggleSong, state.song_visible),
                        check("Piano Roll", AppCommand::TogglePianoRoll, state.piano_roll),
                        check(
                            "Sample Editor",
                            AppCommand::ToggleSampleEditor,
                            state.sample_editor,
                        ),
                        check(
                            "Step Editor",
                            AppCommand::ToggleStepEditor,
                            state.step_editor,
                        ),
                        check(
                            "Slice Editor",
                            AppCommand::ToggleSliceEditor,
                            state.slice_editor,
                        ),
                        check("Tab Editor", AppCommand::ToggleTabEditor, state.tab_editor),
                        check(
                            "Chord Sheet",
                            AppCommand::ToggleChordSheet,
                            state.chord_sheet,
                        ),
                        check(
                            "Chord Trainer",
                            AppCommand::ToggleChordTrainer,
                            state.chord_trainer,
                        ),
                        check("Fretboard", AppCommand::ToggleFretboard, state.fretboard),
                        check(
                            "Detach Fretboard",
                            AppCommand::DetachFretboard,
                            state.fretboard_detached,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Fretboard Options",
                            entries: vec![
                                check(
                                    "Left-handed",
                                    AppCommand::FretboardLeftHanded,
                                    state.fretboard_left_handed,
                                ),
                                check(
                                    "Chord Voicing",
                                    AppCommand::FretboardVoicing,
                                    state.fretboard_voicing,
                                ),
                                MenuEntry::Separator,
                                check(
                                    "Note Names",
                                    AppCommand::SetFretLabels(atomik_ui::FretLabels::Notes),
                                    state.fretboard_labels == atomik_ui::FretLabels::Notes,
                                ),
                                check(
                                    "Fret Numbers",
                                    AppCommand::SetFretLabels(atomik_ui::FretLabels::Frets),
                                    state.fretboard_labels == atomik_ui::FretLabels::Frets,
                                ),
                                check(
                                    "Intervals",
                                    AppCommand::SetFretLabels(atomik_ui::FretLabels::Intervals),
                                    state.fretboard_labels == atomik_ui::FretLabels::Intervals,
                                ),
                            ],
                        }),
                        item(
                            "Switch Piano Roll and Tab",
                            AppCommand::ToggleTabOrPianoRoll,
                        ),
                        MenuEntry::Separator,
                        item("Back to Piano Roll", AppCommand::ShowPianoRoll),
                        item("Next Editor", AppCommand::NextEditor),
                        item("Previous Editor", AppCommand::PreviousEditor),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Launcher",
                    entries: vec![
                        check("Launcher", AppCommand::ToggleLauncher, state.launcher.shown),
                        item("Back to Arrangement", AppCommand::LauncherBack),
                        item("Stop All Clips", AppCommand::LauncherStopAll),
                        check(
                            "Record Launches",
                            AppCommand::LauncherRecord,
                            state.launcher.record,
                        ),
                        item("New Scene", AppCommand::LauncherNewScene),
                        check(
                            "Scene Stops Empty Tracks",
                            AppCommand::LauncherStopEmpty,
                            state.launcher.stop_empty,
                        ),
                        item("Clip to Launcher", AppCommand::LauncherFromArrangement),
                        item(
                            "Launcher Clip to Arrangement",
                            AppCommand::LauncherToArrangement,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Launch Quantize",
                            entries: atomik_model::LaunchQuantize::ALL
                                .into_iter()
                                .map(|q| {
                                    make(
                                        q.label(),
                                        AppCommand::LauncherQuantize(q),
                                        Some(state.launcher.quantize == q),
                                        true,
                                    )
                                })
                                .collect(),
                        }),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Lanes and Markers",
                    entries: vec![
                        check("Tempo Lane", AppCommand::ToggleTempoLane, state.tempo_lane),
                        check(
                            "Energy Lane",
                            AppCommand::ToggleEnergyLane,
                            state.energy_lane,
                        ),
                        enabled(
                            "Refresh Energy Lane",
                            AppCommand::RefreshEnergyLane,
                            state.energy_lane,
                        ),
                        check("Key Lane", AppCommand::ToggleKeyLane, state.key_lane),
                        check("Chord Lane", AppCommand::ToggleChordLane, state.chord_lane),
                        check("Video Row", AppCommand::ToggleVideoRow, state.video_row),
                        check(
                            "Marker Strip",
                            AppCommand::ToggleMarkerStrip,
                            state.marker_strip,
                        ),
                        check(
                            "Song Overview",
                            AppCommand::ToggleSongOverview,
                            state.song_overview,
                        ),
                        check(
                            "Split Arrangement",
                            AppCommand::ToggleSplitArrangement,
                            state.split_arrangement,
                        ),
                        check(
                            "Marker List",
                            AppCommand::ToggleMarkerList,
                            state.marker_list,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Meters and Links",
                    entries: vec![
                        check(
                            "Show Console Links",
                            AppCommand::ToggleConsoleLinks,
                            state.console_links,
                        ),
                        check(
                            "Show Device CPU",
                            AppCommand::ToggleCpuMeters,
                            state.cpu_meters,
                        ),
                        check("Big Meter", AppCommand::ToggleBigMeter, state.big_meter),
                        check(
                            "Detach Big Meter",
                            AppCommand::DetachBigMeter,
                            state.big_meter_detached,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                item("Find Parameter\u{2026}", AppCommand::FindParameter),
                check(
                    "Automation Follows Selection",
                    AppCommand::FollowSelection,
                    state.follow_selection,
                ),
                item("Show Automation Lane", AppCommand::ShowParamLane),
            ],
        },
        Menu {
            title: "Transport",
            entries: vec![
                check(
                    "Play / Stop",
                    transport(TransportAction::TogglePlay),
                    state.playing,
                ),
                check(
                    "Record",
                    transport(TransportAction::ToggleRecord),
                    state.recording,
                ),
                item("Return to Zero", transport(TransportAction::ReturnToZero)),
                MenuEntry::Separator,
                check(
                    "Loop",
                    transport(TransportAction::ToggleLoop),
                    state.loop_enabled,
                ),
                check(
                    "Metronome",
                    transport(TransportAction::ToggleMetronome),
                    state.metronome,
                ),
                check(
                    "Auto-create Lanes",
                    transport(TransportAction::ToggleAutoLanes),
                    state.auto_lanes,
                ),
                check(
                    "Record Parameters into Clips",
                    transport(TransportAction::ToggleClipParams),
                    state.clip_params,
                ),
                MenuEntry::Submenu(Submenu {
                    label: "Clip Parameter Recording Mode",
                    entries: atomik_model::WriteMode::ALL
                        .into_iter()
                        .map(|m| {
                            check(
                                match m {
                                    atomik_model::WriteMode::Overwrite => "Overwrite",
                                    atomik_model::WriteMode::Touch => "Touch",
                                    atomik_model::WriteMode::Latch => "Latch",
                                },
                                transport(TransportAction::ClipParamMode(m)),
                                state.clip_param_mode == m,
                            )
                        })
                        .collect(),
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Practice",
                    entries: vec![
                        item(
                            "Loop Selection",
                            AppCommand::Practice(PracticeAction::LoopSelection),
                        ),
                        MenuEntry::Separator,
                        check(
                            "Speed 50%",
                            AppCommand::Practice(PracticeAction::Speed(50)),
                            state.practice_speed == 50,
                        ),
                        check(
                            "Speed 75%",
                            AppCommand::Practice(PracticeAction::Speed(75)),
                            state.practice_speed == 75,
                        ),
                        check(
                            "Full Speed (100%)",
                            AppCommand::Practice(PracticeAction::Speed(100)),
                            state.practice_speed == 100,
                        ),
                        item("Faster", AppCommand::Practice(PracticeAction::SpeedUp)),
                        item("Slower", AppCommand::Practice(PracticeAction::SpeedDown)),
                        MenuEntry::Separator,
                        check(
                            "Count-in: Off",
                            AppCommand::Practice(PracticeAction::CountIn(0)),
                            state.practice_count_in == 0,
                        ),
                        check(
                            "Count-in: 1 Bar",
                            AppCommand::Practice(PracticeAction::CountIn(1)),
                            state.practice_count_in == 1,
                        ),
                        check(
                            "Count-in: 2 Bars",
                            AppCommand::Practice(PracticeAction::CountIn(2)),
                            state.practice_count_in == 2,
                        ),
                        MenuEntry::Separator,
                        check(
                            "Speed Trainer",
                            AppCommand::Practice(PracticeAction::ToggleTrainer),
                            state.practice_trainer,
                        ),
                        MenuEntry::Separator,
                        check(
                            "Listen and Grade",
                            AppCommand::Practice(PracticeAction::ToggleListen),
                            state.practice_listen,
                        ),
                        item(
                            "Next Listening Input",
                            AppCommand::Practice(PracticeAction::ListenInput),
                        ),
                        item(
                            "Calibrate Listening Latency",
                            AppCommand::Practice(PracticeAction::ListenCalibrate),
                        ),
                        item(
                            "Clear Results",
                            AppCommand::Practice(PracticeAction::ListenClear),
                        ),
                    ],
                }),
                MenuEntry::Separator,
                item("Add Marker", AppCommand::AddMarker),
                item("Add Range Marker from Loop", AppCommand::AddRangeFromLoop),
                item("Set End Marker at Playhead", AppCommand::SetEndMarker),
                item("Set Left Locator at Playhead", AppCommand::SetLeftLocator),
                item("Set Right Locator at Playhead", AppCommand::SetRightLocator),
                item("Previous Marker", AppCommand::PreviousMarker),
                item("Next Marker", AppCommand::NextMarker),
                MenuEntry::Separator,
                quantize("Input Quantize: Off", InputQuantize::OFF),
                quantize("Input Quantize: 1/8", InputQuantize::EIGHTH),
                quantize("Input Quantize: 1/16", InputQuantize::SIXTEENTH),
                MenuEntry::Separator,
                item("Song Key\u{2026}", AppCommand::SetSongKey),
                item("Detect Song Key", AppCommand::DetectKey),
                item("Detect Key from Audio", AppCommand::DetectKeyFromAudio),
                item(
                    "Detect Chords from Audio\u{2026}",
                    AppCommand::DetectChordsFromAudio,
                ),
            ],
        },
        Menu {
            title: "Mixer",
            entries: vec![
                check("Console", AppCommand::ToggleConsole, state.console),
                check(
                    "Maximise Console",
                    AppCommand::MaximiseConsole,
                    state.console_maximised,
                ),
                MenuEntry::Separator,
                item("Add Channel\u{2026}", AppCommand::AddChannel),
                item("Route to New Output Bus", AppCommand::RouteToNewBus),
                item("Create Parallel Channel", AppCommand::CreateParallel),
                item("Delete Channel", AppCommand::RemoveChannel),
                MenuEntry::Submenu(Submenu {
                    label: "Sort Selected",
                    entries: vec![
                        enabled(
                            "By Name",
                            AppCommand::SortChannels(SortKey::Name),
                            state.strip.can_sort,
                        ),
                        enabled(
                            "By Type",
                            AppCommand::SortChannels(SortKey::Type),
                            state.strip.can_sort,
                        ),
                        enabled(
                            "By Track Order",
                            AppCommand::SortChannels(SortKey::TrackOrder),
                            state.strip.can_sort,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Groups and VCAs",
                    entries: vec![
                        enabled(
                            "Create VCA from Selection",
                            AppCommand::CreateVca,
                            state.vca.can_create,
                        ),
                        enabled(
                            "Create VCA from Folder",
                            AppCommand::CreateVcaForFolder,
                            state.vca.can_folder,
                        ),
                        enabled(
                            "Route Folder to New Bus",
                            AppCommand::RouteFolder(None),
                            state.vca.can_route_folder,
                        ),
                        enabled(
                            "Stop Routing Folder",
                            AppCommand::UnrouteFolder,
                            state.vca.can_unroute_folder,
                        ),
                        enabled("Add to VCA", AppCommand::AddToVca(None), state.vca.can_add),
                        enabled(
                            "Remove from VCA",
                            AppCommand::RemoveFromVca,
                            state.vca.can_remove,
                        ),
                        enabled(
                            "Delete VCA",
                            AppCommand::DeleteVca(None),
                            state.vca.can_delete,
                        ),
                        enabled(
                            "Route Group to New Bus",
                            AppCommand::RouteVca(None),
                            state.vca.can_route,
                        ),
                        enabled(
                            "Stop Routing Group",
                            AppCommand::UnrouteVca(None),
                            state.vca.can_unroute,
                        ),
                        enabled(
                            "Nest Group in Group",
                            AppCommand::NestVca(None),
                            state.vca.can_nest,
                        ),
                        enabled(
                            "Take Group Out of Group",
                            AppCommand::UnnestVca(None),
                            state.vca.can_unnest,
                        ),
                        check("Link Faders", AppCommand::LinkFaders, state.link_faders),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Channel Strip",
                    entries: vec![
                        enabled(
                            "Toggle Polarity",
                            AppCommand::TogglePolarity,
                            state.strip.can_polarity,
                        ),
                        enabled(
                            "Bypass All Inserts",
                            AppCommand::BypassAllInserts,
                            state.strip.can_bypass,
                        ),
                        enabled(
                            "Clear Inserts",
                            AppCommand::ClearInserts,
                            state.strip.can_clear_inserts,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Copy Channel Settings",
                            AppCommand::CopySettings(SettingsSection::All),
                            state.strip.can_copy_settings,
                        ),
                        enabled(
                            "Paste Channel Settings",
                            AppCommand::PasteSettings,
                            state.strip.can_paste_settings,
                        ),
                        enabled(
                            "Reset Channel",
                            AppCommand::ResetStrip,
                            state.strip.can_reset,
                        ),
                        enabled(
                            "Lock / Unlock Channel",
                            AppCommand::LockChannel,
                            state.strip.can_reset,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Snapshots",
                    entries: vec![
                        enabled(
                            "Store Snapshot",
                            AppCommand::StoreSnapshot,
                            state.snapshots.can_store,
                        ),
                        enabled(
                            "Update Snapshot",
                            AppCommand::UpdateSnapshot(None),
                            state.snapshots.can_update,
                        ),
                        enabled(
                            "Recall Snapshot",
                            AppCommand::RecallSnapshot(None),
                            state.snapshots.can_recall,
                        ),
                        enabled(
                            "Recall Next Snapshot",
                            AppCommand::RecallNextSnapshot,
                            state.snapshots.can_cycle,
                        ),
                        enabled(
                            "Recall Previous Snapshot",
                            AppCommand::RecallPreviousSnapshot,
                            state.snapshots.can_cycle,
                        ),
                        enabled(
                            "Morph to Next Snapshot",
                            AppCommand::MorphSnapshot(None),
                            state.snapshots.can_morph,
                        ),
                        enabled(
                            "Morph to Previous Snapshot",
                            AppCommand::MorphPreviousSnapshot,
                            state.snapshots.can_morph,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Morph Time",
                            entries: [
                                ("1 Second", 1u8),
                                ("2 Seconds", 2),
                                ("4 Seconds", 4),
                                ("8 Seconds", 8),
                            ]
                            .into_iter()
                            .map(|(label, s)| {
                                check(
                                    label,
                                    AppCommand::MorphTime(s),
                                    state.snapshots.morph_seconds == s,
                                )
                            })
                            .collect(),
                        }),
                        enabled(
                            "Snapshot Includes Effects",
                            AppCommand::SnapshotEffects,
                            state.snapshots.can_effects,
                        ),
                        enabled(
                            "Compare A/B",
                            AppCommand::CompareSnapshot(None),
                            state.snapshots.can_compare,
                        ),
                        enabled(
                            "End Compare",
                            AppCommand::EndCompare,
                            state.snapshots.comparing,
                        ),
                        enabled(
                            "Delete Snapshot",
                            AppCommand::DeleteSnapshot(None),
                            state.snapshots.can_delete,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                check(
                    "Delay Compensation",
                    AppCommand::ToggleCompensation,
                    state.compensation,
                ),
                check(
                    "Align Returns",
                    AppCommand::ToggleReturnAlignment,
                    state.align_returns,
                ),
                check(
                    "Sends Follow Bus",
                    AppCommand::ToggleSendFollow,
                    state.send_follow,
                ),
                MenuEntry::Submenu(Submenu {
                    label: "Meter Mode",
                    entries: [
                        ("Peak Meters", MeterMode::Peak),
                        ("PPM Meters", MeterMode::Ppm),
                        ("VU Meters", MeterMode::Vu),
                    ]
                    .into_iter()
                    .map(|(label, mode)| {
                        check(
                            label,
                            AppCommand::MeterMode(mode),
                            state.strip.meter_mode == mode,
                        )
                    })
                    .collect(),
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Control and Macros",
                    entries: vec![
                        check("MIDI Learn", AppCommand::MidiLearn, state.midi.learning),
                        enabled("MIDI Mappings\u{2026}", AppCommand::MidiMappings, true),
                        MenuEntry::Submenu(Submenu {
                            label: "Map Command",
                            entries: atomik_model::RemoteCommand::ALL
                                .iter()
                                .map(|c| {
                                    MenuEntry::Item(MenuItem {
                                        label: Cow::Owned(c.label()),
                                        command: AppCommand::MapCommand(*c),
                                        shortcut: None,
                                        checked: None,
                                        enabled: true,
                                    })
                                })
                                .collect(),
                        }),
                        make(
                            "Lock Surfaces to Selection",
                            AppCommand::LockSurfaces,
                            Some(state.midi.locked),
                            state.midi.surfaces,
                        ),
                        enabled(
                            "Export MIDI Mapping Preset\u{2026}",
                            AppCommand::ExportMidiPreset,
                            state.midi.has_maps,
                        ),
                        enabled(
                            "Import MIDI Mapping Preset\u{2026}",
                            AppCommand::ImportMidiPreset,
                            true,
                        ),
                        enabled(
                            "Clear MIDI Mappings",
                            AppCommand::ClearMidiMaps,
                            state.midi.has_maps,
                        ),
                        MenuEntry::Separator,
                        enabled("Macros\u{2026}", AppCommand::MacroPanel, true),
                        enabled("New Macro Bank", AppCommand::NewMacroBank, true),
                    ],
                }),
            ],
        },
        Menu {
            title: "Analyze",
            entries: vec![
                item("Sound Analyst\u{2026}", AppCommand::SoundAnalyst),
                enabled("Reference Panel\u{2026}", AppCommand::ReferencePanel, true),
                MenuEntry::Submenu(Submenu {
                    label: "Reference",
                    entries: vec![
                        check(
                            "Listen to Reference",
                            AppCommand::ToggleReference,
                            state.reference.listening,
                        ),
                        enabled(
                            "Add Reference Track\u{2026}",
                            AppCommand::AddReference,
                            usize::from(state.reference.count) < atomik_model::MAX_REFERENCES,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Select Reference Track",
                            // Without a reference the first row is there, greyed.
                            entries: REFERENCE_LABELS
                                .iter()
                                .take(usize::from(state.reference.count).max(1))
                                .enumerate()
                                .map(|(i, label)| {
                                    if i < usize::from(state.reference.count) {
                                        check(
                                            label,
                                            AppCommand::SelectReference(i as u8),
                                            usize::from(state.reference.selected) == i,
                                        )
                                    } else {
                                        enabled(label, AppCommand::SelectReference(0), false)
                                    }
                                })
                                .collect(),
                        }),
                        enabled(
                            "Next Reference Track",
                            AppCommand::NextReference,
                            state.reference.count > 1,
                        ),
                        enabled(
                            "Remove Reference Track",
                            AppCommand::RemoveReference,
                            state.reference.count > 0,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Start at Playhead Position",
                            AppCommand::ReferenceCue(true),
                            state.reference.count > 0,
                        ),
                        check(
                            "Follow Playhead",
                            AppCommand::ReferenceCue(false),
                            state.reference.count > 0 && !state.reference.has_cue,
                        ),
                        check(
                            "Match Reference Level",
                            AppCommand::ReferenceMatch,
                            state.reference.level_match,
                        ),
                        MenuEntry::Submenu(Submenu {
                            label: "Reference Band",
                            entries: [
                                ("Full Range", ReferenceBand::Full),
                                ("Sub", ReferenceBand::Sub),
                                ("Low", ReferenceBand::Low),
                                ("Mid", ReferenceBand::Mid),
                                ("High", ReferenceBand::High),
                            ]
                            .into_iter()
                            .map(|(label, band)| {
                                check(
                                    label,
                                    AppCommand::ReferenceBand(band),
                                    state.reference.band == band,
                                )
                            })
                            .collect(),
                        }),
                        MenuEntry::Submenu(Submenu {
                            label: "Reference Stereo Solo",
                            entries: [
                                ("Left and Right", ReferenceSolo::Off),
                                ("Mid", ReferenceSolo::Mid),
                                ("Side", ReferenceSolo::Side),
                            ]
                            .into_iter()
                            .map(|(label, solo)| {
                                check(
                                    label,
                                    AppCommand::ReferenceSolo(solo),
                                    state.reference.solo == solo,
                                )
                            })
                            .collect(),
                        }),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Translation Lens",
                    entries: vec![
                        check(
                            "Headphones",
                            AppCommand::LensHeadphones,
                            state.lens.is_neutral(),
                        ),
                        check(
                            "Small Speaker",
                            AppCommand::LensSmallSpeaker,
                            state.lens.voicing == atomik_engine::LensVoicing::SmallSpeaker,
                        ),
                        check(
                            "Club Sub",
                            AppCommand::LensClubSub,
                            state.lens.voicing == atomik_engine::LensVoicing::ClubSub,
                        ),
                        check("Mono", AppCommand::LensMono, state.lens.mono),
                    ],
                }),
                MenuEntry::Separator,
                enabled("Check Mix\u{2026}", AppCommand::CheckMix, true),
                enabled("Masking Map\u{2026}", AppCommand::MaskingMap, true),
                enabled(
                    "Kick and Bass Check\u{2026}",
                    AppCommand::KickBassCheck,
                    true,
                ),
                enabled("Will the Bass Read?\u{2026}", AppCommand::BassRead, true),
                item("Find Repetition\u{2026}", AppCommand::FindRepetition),
                MenuEntry::Separator,
                item("Delivery Targets\u{2026}", AppCommand::DeliveryTargets),
                MenuEntry::Submenu(Submenu {
                    label: "Bounce Channels",
                    entries: vec![
                        enabled(
                            "Bounce Channels to Tracks",
                            AppCommand::BounceChannels,
                            state.freeze.can_bounce_channels,
                        ),
                        enabled(
                            "Bounce Channels to Tracks (Before Fader)",
                            AppCommand::BounceChannelsPreFader,
                            state.freeze.can_bounce_channels,
                        ),
                        enabled(
                            "Bounce Channels to Tracks (Dry)",
                            AppCommand::BounceChannelsDry,
                            state.freeze.can_bounce_channels,
                        ),
                        MenuEntry::Separator,
                        check(
                            "Mute Originals",
                            AppCommand::BounceChannelsMute,
                            state.freeze.mute_channels,
                        ),
                    ],
                }),
            ],
        },
        Menu {
            title: "Create",
            entries: vec![
                item("Create Instrument\u{2026}", AppCommand::CreateInstrument),
                item("Create Effect\u{2026}", AppCommand::CreateEffect),
                item("Create Player\u{2026}", AppCommand::CreatePlayer),
                item("Create Audio Track", AppCommand::CreateAudioTrack),
                item(
                    "Create Mixer Channel\u{2026}",
                    AppCommand::CreateMixerChannel,
                ),
            ],
        },
        Menu {
            title: "Track",
            entries: vec![
                enabled("Group Tracks", AppCommand::GroupTracks, state.org.can_group),
                enabled("Ungroup", AppCommand::UngroupTracks, state.org.in_folder),
                enabled(
                    if state.org.collapsed {
                        "Expand Folder"
                    } else {
                        "Collapse Folder"
                    },
                    AppCommand::ToggleFolder,
                    state.org.in_folder,
                ),
                enabled(
                    "Rename Folder\u{2026}",
                    AppCommand::RenameFolder,
                    state.org.folder_selected,
                ),
                MenuEntry::Separator,
                enabled(
                    "Move Track Up",
                    AppCommand::MoveTrackUp,
                    state.org.can_move_up,
                ),
                enabled(
                    "Move Track Down",
                    AppCommand::MoveTrackDown,
                    state.org.can_move_down,
                ),
                enabled(
                    "Rename Track\u{2026}",
                    AppCommand::RenameTrack,
                    state.org.track_selected,
                ),
                enabled(
                    "Track Comment\u{2026}",
                    AppCommand::TrackComment,
                    state.org.track_selected,
                ),
                enabled(
                    "Delete Track and Device",
                    AppCommand::DeleteTrackAndDevice,
                    state.org.track_selected,
                ),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Note Lanes",
                    entries: vec![
                        enabled("Add Note Lane", AppCommand::AddNoteLane, state.lane.can_add),
                        enabled(
                            "Rename Note Lane\u{2026}",
                            AppCommand::RenameNoteLane,
                            state.lane.can_rename,
                        ),
                        enabled(
                            "Delete Note Lane",
                            AppCommand::DeleteNoteLane,
                            state.lane.can_delete,
                        ),
                        make(
                            "Mute Lane",
                            AppCommand::ToggleLaneMute,
                            Some(state.lane.muted),
                            state.lane.can_rename,
                        ),
                        enabled(
                            "Merge Note Lanes",
                            AppCommand::MergeNoteLanes,
                            state.lane.can_merge,
                        ),
                        enabled(
                            "Explode Notes to Lanes",
                            AppCommand::ExplodeNotes,
                            state.lane.can_explode,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Freeze",
                    entries: vec![
                        enabled(
                            "Freeze Track",
                            AppCommand::FreezeTrack,
                            state.freeze.can_freeze,
                        ),
                        enabled(
                            "Freeze Track up to Selected Device",
                            AppCommand::FreezeTrackToDevice,
                            state.freeze.can_freeze,
                        ),
                        check(
                            "Freeze with Tail",
                            AppCommand::FreezeTail,
                            state.freeze.tail,
                        ),
                        check(
                            "Freeze with Strip",
                            AppCommand::FreezeStrip,
                            state.freeze.strip,
                        ),
                        enabled(
                            "Re-render Frozen Track",
                            AppCommand::RefreezeTrack,
                            state.freeze.can_refreeze,
                        ),
                        enabled(
                            "Unfreeze Track",
                            AppCommand::UnfreezeTrack,
                            state.freeze.can_unfreeze,
                        ),
                        enabled(
                            "Unfreeze Track and Keep Audio",
                            AppCommand::UnfreezeTrackKeep,
                            state.freeze.can_unfreeze,
                        ),
                        enabled("Cancel Freeze", AppCommand::FreezeCancel, state.freeze.busy),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Bounce",
                    entries: vec![
                        enabled(
                            "Bounce in Place",
                            AppCommand::BounceInPlace,
                            state.freeze.can_bounce,
                        ),
                        enabled(
                            "Bounce in Place and Mute Originals",
                            AppCommand::BounceInPlaceMute,
                            state.freeze.can_bounce,
                        ),
                        enabled(
                            "Bounce Clips to New Track (Dry)",
                            AppCommand::BounceClipDry,
                            state.freeze.can_bounce,
                        ),
                        enabled(
                            "Bounce Range in Place",
                            AppCommand::BounceRange,
                            state.freeze.can_bounce_range,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Bounce Clip to Sampler",
                            AppCommand::BounceClipToSampler,
                            state.freeze.can_bounce,
                        ),
                        enabled(
                            "Bounce Clip to WAV File\u{2026}",
                            AppCommand::BounceClipToFile,
                            state.freeze.can_bounce,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Players",
                    entries: vec![
                        enabled(
                            "Send Players to Track",
                            AppCommand::SendPlayersToTrack,
                            state.freeze.players,
                        ),
                        check(
                            "Direct Record",
                            AppCommand::DirectRecord,
                            state.freeze.direct_record,
                        ),
                        enabled(
                            "Fold All Players",
                            AppCommand::FoldPlayers,
                            state.freeze.players,
                        ),
                        enabled(
                            "Bypass All Players",
                            AppCommand::BypassPlayers,
                            state.freeze.players,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Generate Progression",
                            AppCommand::WheelGenerate,
                            state.freeze.wheel,
                        ),
                        enabled(
                            "Send Progression to Chord Lane",
                            AppCommand::WheelToChordLane,
                            state.freeze.wheel,
                        ),
                        enabled(
                            "Send Progression to Clip",
                            AppCommand::WheelToClip,
                            state.freeze.wheel,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                item("Add Pattern Lane", AppCommand::AddPatternLane),
                item("Pattern Lane to Notes", AppCommand::PatternLaneToNotes),
                item("Edit Track Controllers", AppCommand::EditTrackControllers),
                enabled(
                    "Add Reverb Send\u{2026}",
                    AppCommand::AddReverbSend,
                    state.can_reverb_send,
                ),
                MenuEntry::Submenu(Submenu {
                    label: "Quick Sidechain",
                    entries: vec![
                        enabled(
                            "Duck from\u{2026}",
                            AppCommand::DuckFrom,
                            state.duck.can_duck,
                        ),
                        enabled(
                            "Duck from (Pre-Fader)\u{2026}",
                            AppCommand::DuckFromPre,
                            state.duck.can_duck,
                        ),
                        enabled("Gentle Pump", AppCommand::GentlePump, state.duck.can_pump),
                        enabled(
                            "Remove Ducking",
                            AppCommand::RemoveDucking,
                            state.duck.has_ducking,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Rumble Maker",
                    entries: RumbleChoice::ALL
                        .into_iter()
                        .map(|c| item(c.label(), AppCommand::RumbleMaker(c)))
                        .collect(),
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Reverse Reverb Print",
                    entries: SwellLength::ALL
                        .into_iter()
                        .map(|l| item(l.label(), AppCommand::ReverseReverbPrint(l)))
                        .collect(),
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Add Transition",
                    entries: TransitionChoice::ALL
                        .into_iter()
                        .flat_map(|c| {
                            let separator = c.starts_group().then_some(MenuEntry::Separator);
                            separator
                                .into_iter()
                                .chain([item(c.label(), AppCommand::AddTransition(c))])
                        })
                        .collect(),
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Lane Height and Folding",
                    entries: vec![
                        item("Fold Automation Lanes", AppCommand::FoldLanes(true)),
                        item("Unfold Automation Lanes", AppCommand::FoldLanes(false)),
                        MenuEntry::Separator,
                        item(
                            "Track Height: Small",
                            AppCommand::TrackHeight(HeightPreset::Small),
                        ),
                        item(
                            "Track Height: Medium",
                            AppCommand::TrackHeight(HeightPreset::Medium),
                        ),
                        item(
                            "Track Height: Large",
                            AppCommand::TrackHeight(HeightPreset::Large),
                        ),
                        item(
                            "Track Height: Fit",
                            AppCommand::TrackHeight(HeightPreset::Fit),
                        ),
                        item(
                            "Track Height: Minimise / Restore",
                            AppCommand::TrackHeight(HeightPreset::Minimise),
                        ),
                    ],
                }),
            ],
        },
        Menu {
            title: "Audio",
            entries: vec![
                item("Settings\u{2026}", AppCommand::AudioSettings),
                item("Plugins\u{2026}", AppCommand::PluginSettings),
                item("Restart Audio", AppCommand::RestartAudio),
                item("Rescan MIDI Ports", AppCommand::RescanMidi),
                MenuEntry::Submenu(Submenu {
                    label: "Input Channels",
                    entries: [
                        ("0 (off)", 0u16),
                        ("1", 1),
                        ("2", 2),
                        ("4", 4),
                        ("8", 8),
                        ("16", 16),
                        ("32", 32),
                        ("64", 64),
                    ]
                    .into_iter()
                    .map(|(label, n)| {
                        check(
                            label,
                            AppCommand::InputChannels(n),
                            state.input_channels == n,
                        )
                    })
                    .collect(),
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Output Channels",
                    entries: [
                        ("1", 1u16),
                        ("2", 2),
                        ("4", 4),
                        ("8", 8),
                        ("16", 16),
                        ("32", 32),
                        ("64", 64),
                    ]
                    .into_iter()
                    .map(|(label, n)| {
                        check(
                            label,
                            AppCommand::OutputChannels(n),
                            state.output_channels == n,
                        )
                    })
                    .collect(),
                }),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Clip Gain",
                    entries: vec![
                        enabled(
                            "Clip Gain: Up 1 dB",
                            AppCommand::AudioGain(GainStep::Up),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Clip Gain: Down 1 dB",
                            AppCommand::AudioGain(GainStep::Down),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Clip Gain: Reset",
                            AppCommand::AudioGain(GainStep::Reset),
                            state.audio.can_edit,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Fades",
                    entries: vec![
                        enabled(
                            "Fades: 5 ms Declick",
                            AppCommand::AudioFades(true),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Fades: None",
                            AppCommand::AudioFades(false),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Clear Gain Envelope",
                            AppCommand::AudioClearEnvelope,
                            state.audio.envelope,
                        ),
                        MenuEntry::Separator,
                        enabled(
                            "Fade Shape: Linear",
                            AppCommand::AudioFadeShape(FadeCurve::Linear),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Fade Shape: Equal Power",
                            AppCommand::AudioFadeShape(FadeCurve::EqualPower),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Fade Shape: Exponential",
                            AppCommand::AudioFadeShape(FadeCurve::Exponential),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Fade Shape: S-curve",
                            AppCommand::AudioFadeShape(FadeCurve::SCurve),
                            state.audio.can_edit,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Crossfade",
                    entries: vec![
                        enabled(
                            "Crossfade: Off",
                            AppCommand::AudioCrossfade(None),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Crossfade: Linear",
                            AppCommand::AudioCrossfade(Some(FadeCurve::Linear)),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Crossfade: Equal Power",
                            AppCommand::AudioCrossfade(Some(FadeCurve::EqualPower)),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Crossfade: Exponential",
                            AppCommand::AudioCrossfade(Some(FadeCurve::Exponential)),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Crossfade: S-curve",
                            AppCommand::AudioCrossfade(Some(FadeCurve::SCurve)),
                            state.audio.can_edit,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Warp",
                    entries: vec![
                        enabled("Warp Audio", AppCommand::AudioWarp, state.audio.can_warp),
                        enabled(
                            "Warp to Song Tempo",
                            AppCommand::AudioWarpTempo,
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Warp Settings\u{2026}",
                            AppCommand::AudioWarpPanel,
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Warp Mode: Beats",
                            AppCommand::AudioWarpMode(WarpMode::Beats),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Warp Mode: Tonal",
                            AppCommand::AudioWarpMode(WarpMode::Tonal),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Warp Mode: Repitch",
                            AppCommand::AudioWarpMode(WarpMode::Repitch),
                            state.audio.can_edit,
                        ),
                        enabled(
                            "Warp Loop as 1 Bar",
                            AppCommand::AudioWarpBars(1),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Warp Loop as 2 Bars",
                            AppCommand::AudioWarpBars(2),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Warp Loop as 4 Bars",
                            AppCommand::AudioWarpBars(4),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Warp Loop as 8 Bars",
                            AppCommand::AudioWarpBars(8),
                            state.audio.can_warp,
                        ),
                    ],
                }),
                MenuEntry::Submenu(Submenu {
                    label: "Transpose",
                    entries: vec![
                        enabled(
                            "Transpose: Up a Semitone",
                            AppCommand::AudioTranspose(TransposeStep::Up),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Transpose: Down a Semitone",
                            AppCommand::AudioTranspose(TransposeStep::Down),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Transpose: Up an Octave",
                            AppCommand::AudioTranspose(TransposeStep::OctaveUp),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Transpose: Down an Octave",
                            AppCommand::AudioTranspose(TransposeStep::OctaveDown),
                            state.audio.can_warp,
                        ),
                        enabled(
                            "Transpose: Reset",
                            AppCommand::AudioTranspose(TransposeStep::Reset),
                            state.audio.can_warp,
                        ),
                    ],
                }),
                MenuEntry::Separator,
                enabled(
                    "Audio to Notes\u{2026}",
                    AppCommand::AudioToNotes,
                    state.audio.can_edit,
                ),
                MenuEntry::Separator,
                ara_edit_entry(state, songs.ara_plugins),
                enabled("Open ARA Editor", AppCommand::AraOpen, state.audio.ara_clip),
                enabled(
                    "Detach ARA Edit (Keep the Sound)",
                    AppCommand::AraRemoveKeep,
                    state.audio.ara_clip,
                ),
                enabled(
                    "Detach ARA Edit (Restore the Original)",
                    AppCommand::AraRemove,
                    state.audio.ara_clip,
                ),
                enabled(
                    "Make ARA Edit Unique",
                    AppCommand::AraMakeUnique,
                    state.audio.ara_clip,
                ),
                enabled(
                    "Reload ARA Plugin",
                    AppCommand::AraReload,
                    state.audio.ara_clip,
                ),
            ],
        },
        // The playback and recording settings, gathered: each entry is the command it already
        // has in its own menu, which keeps working.
        Menu {
            title: "Options",
            entries: vec![
                check(
                    "Click",
                    transport(TransportAction::ToggleMetronome),
                    state.metronome,
                ),
                check("Pre-count", AppCommand::TogglePreCount, state.pre_count),
                MenuEntry::Separator,
                quantize("Input Quantize: Off", InputQuantize::OFF),
                quantize("Input Quantize: 1/8", InputQuantize::EIGHTH),
                quantize("Input Quantize: 1/16", InputQuantize::SIXTEENTH),
                MenuEntry::Separator,
                item("Chase Notes", AppCommand::ToggleChase),
                check(
                    "Delay Compensation",
                    AppCommand::ToggleCompensation,
                    state.compensation,
                ),
                check(
                    "Align Returns",
                    AppCommand::ToggleReturnAlignment,
                    state.align_returns,
                ),
                MenuEntry::Separator,
                MenuEntry::Submenu(Submenu {
                    label: "Sync",
                    entries: vec![
                        check(
                            "MIDI Clock Out",
                            AppCommand::ToggleClockOut,
                            state.clock_out,
                        ),
                        check(
                            "Send Clock While Stopped",
                            AppCommand::ToggleClockWhileStopped,
                            state.clock_while_stopped,
                        ),
                        check(
                            "Follow MIDI Clock",
                            AppCommand::ToggleClockIn,
                            state.follow_clock,
                        ),
                        check(
                            "Follow Tempo Only",
                            AppCommand::ToggleClockTempoOnly,
                            state.follow_tempo_only,
                        ),
                        MenuEntry::Separator,
                        lock("Clock Lock: Tight", ClockLock::Tight),
                        lock("Clock Lock: Normal", ClockLock::Normal),
                        lock("Clock Lock: Loose", ClockLock::Loose),
                    ],
                }),
                MenuEntry::Separator,
                item("Settings\u{2026}", AppCommand::AudioSettings),
                item("Audio and MIDI Setup\u{2026}", AppCommand::AudioSetup),
                item("Plugin Manager\u{2026}", AppCommand::PluginManager),
            ],
        },
        Menu {
            title: "Window",
            entries: vec![
                enabled(
                    "Main Window",
                    AppCommand::FocusWindow(WindowKind::Main),
                    true,
                ),
                enabled(
                    "Rack Window",
                    AppCommand::FocusWindow(WindowKind::Rack),
                    state.rack_detached,
                ),
                enabled(
                    "Mixer Window",
                    AppCommand::FocusWindow(WindowKind::Console),
                    state.console_detached,
                ),
                MenuEntry::Separator,
                item("New Song Window", AppCommand::NewSongWindow),
                item(
                    "Open Song in New Window\u{2026}",
                    AppCommand::OpenSongWindow,
                ),
                enabled(
                    "Close Song Window",
                    AppCommand::CloseSongWindow,
                    songs.names.len() > 1,
                ),
                MenuEntry::Separator,
                enabled("Next Song", AppCommand::NextSong, songs.names.len() > 1),
                enabled(
                    "Previous Song",
                    AppCommand::PreviousSong,
                    songs.names.len() > 1,
                ),
            ]
            .into_iter()
            .chain(
                // One song needs no list: the entries are the songs and nothing to pick from.
                (songs.names.len() > 1)
                    .then(|| {
                        std::iter::once(MenuEntry::Separator).chain(
                            songs.names.iter().take(SONG_ARGS.len()).enumerate().map(
                                |(i, name)| {
                                    MenuEntry::Item(MenuItem {
                                        label: Cow::Owned(name.clone()),
                                        command: AppCommand::ActivateSong(i),
                                        shortcut: None,
                                        checked: Some(i == songs.current),
                                        enabled: true,
                                    })
                                },
                            ),
                        )
                    })
                    .into_iter()
                    .flatten(),
            )
            .collect(),
        },
        Menu {
            title: "Help",
            entries: vec![
                item("Command Palette\u{2026}", AppCommand::CommandPalette),
                item("Guided Tour", AppCommand::GuidedTour),
                item("First Beat Tour", AppCommand::FirstBeatTour),
                check("Help Mode", AppCommand::HelpMode, state.help_mode),
                item("Keyboard Shortcuts", AppCommand::KeyboardShortcuts),
                item("Manual", AppCommand::Manual),
                item("Documentation", AppCommand::Documentation),
                item("Report an Issue", AppCommand::ReportIssue),
                item("Check for Updates", AppCommand::CheckForUpdates),
                item("Assistant Send Log", AppCommand::AssistantSendLog),
                MenuEntry::Separator,
                item("Export Diagnostics\u{2026}", AppCommand::ExportDiagnostics),
                item(
                    "Export Device Parameter List\u{2026}",
                    AppCommand::ExportDeviceInfo,
                ),
                MenuEntry::Separator,
                item("About Atomik Rack", AppCommand::About),
            ],
        },
    ];
    name_vca_items(&mut menus, state, songs.vcas);
    name_bus_items(&mut menus, state, songs.buses);
    menus
}

/// The Edit with ARA Plugin entry of the Audio menu: a row per installed ARA plugin, or
/// one dimmed item when there is none (an audio clip must be selected for a row to work).
fn ara_edit_entry(state: &MenuState, plugins: &[String]) -> MenuEntry {
    if plugins.is_empty() {
        return MenuEntry::Item(MenuItem {
            label: Cow::Borrowed("Edit with ARA Plugin"),
            command: AppCommand::AraEdit(0),
            shortcut: None,
            checked: None,
            enabled: false,
        });
    }
    MenuEntry::Submenu(Submenu {
        label: "Edit with ARA Plugin",
        entries: plugins
            .iter()
            .take(ARA_EDIT_ARGS.len())
            .enumerate()
            .map(|(i, name)| {
                MenuEntry::Item(MenuItem {
                    label: Cow::Owned(name.clone()),
                    command: AppCommand::AraEdit(i),
                    shortcut: None,
                    checked: None,
                    enabled: state.audio.can_edit,
                })
            })
            .collect(),
    })
}

/// The Mixer menu's Route Folder to Bus submenu (in Groups and VCAs), with a row per output bus,
/// after Stop Routing Folder (nothing when the song has no bus).
fn name_bus_items(menus: &mut [Menu], state: &MenuState, buses: &[(u32, String)]) {
    if buses.is_empty() {
        return;
    }
    let entries = buses
        .iter()
        .take(MAX_NAMED_VCAS)
        .map(|(n, name)| {
            MenuEntry::Item(MenuItem {
                label: Cow::Owned(name.clone()),
                command: AppCommand::RouteFolder(Some(*n)),
                shortcut: None,
                checked: None,
                enabled: state.vca.can_route_folder,
            })
        })
        .collect();
    let submenu = MenuEntry::Submenu(Submenu {
        label: "Route Folder to Bus",
        entries,
    });
    if let Some(menu) = menus.iter_mut().find(|m| m.title == "Mixer") {
        insert_after(
            &mut menu.entries,
            &|e| matches!(e, MenuEntry::Item(i) if i.command == AppCommand::UnrouteFolder),
            &[submenu],
        );
    }
}

/// Inserts `new` after the entry of `entries` that `is` picks, looking into the submenus too:
/// `true` when it was found.
fn insert_after(
    entries: &mut Vec<MenuEntry>,
    is: &dyn Fn(&MenuEntry) -> bool,
    new: &[MenuEntry],
) -> bool {
    if let Some(at) = entries.iter().position(is) {
        entries.splice(at + 1..at + 1, new.iter().cloned());
        return true;
    }
    entries.iter_mut().any(|e| match e {
        MenuEntry::Submenu(s) => insert_after(&mut s.entries, is, new),
        _ => false,
    })
}

/// The Mixer menu's items that name a group: with groups in the song, Add to Group and Delete
/// Group submenus with a row per group follow Delete VCA (in Groups and VCAs).
fn name_vca_items(menus: &mut [Menu], state: &MenuState, vcas: &[(u32, String)]) {
    if vcas.is_empty() {
        return;
    }
    let rows = |command: fn(u32) -> AppCommand, on: bool| -> Vec<MenuEntry> {
        vcas.iter()
            .take(MAX_NAMED_VCAS)
            .map(|(id, name)| {
                MenuEntry::Item(MenuItem {
                    label: Cow::Owned(name.clone()),
                    command: command(*id),
                    shortcut: None,
                    checked: None,
                    enabled: on,
                })
            })
            .collect()
    };
    let named = [
        MenuEntry::Submenu(Submenu {
            label: "Add to Group",
            entries: rows(|id| AppCommand::AddToVca(Some(id)), state.vca.can_add),
        }),
        MenuEntry::Submenu(Submenu {
            label: "Delete Group",
            entries: rows(|id| AppCommand::DeleteVca(Some(id)), true),
        }),
        MenuEntry::Submenu(Submenu {
            label: "Route Group to Bus",
            entries: rows(|id| AppCommand::RouteVca(Some(id)), state.vca.can_route),
        }),
        MenuEntry::Submenu(Submenu {
            label: "Stop Routing Group",
            entries: rows(|id| AppCommand::UnrouteVca(Some(id)), state.vca.can_unroute),
        }),
        MenuEntry::Submenu(Submenu {
            label: "Nest Group in",
            entries: rows(|id| AppCommand::NestVca(Some(id)), state.vca.can_nest),
        }),
    ];
    if let Some(menu) = menus.iter_mut().find(|m| m.title == "Mixer") {
        insert_after(
            &mut menu.entries,
            &|e| matches!(e, MenuEntry::Item(i) if i.command == AppCommand::DeleteVca(None)),
            &named,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atomik_ui::keymap::{Os, Profile, Registry};

    fn legacy(os: Os) -> Keymap {
        Keymap::bundled(Profile::Legacy, os)
    }

    fn state() -> MenuState {
        MenuState {
            flip: Flip::Front,
            cables: CableVisibility::Show,
            browser: false,
            file_browser: false,
            piano_keys: false,
            track_panel: false,
            history_panel: false,
            help_mode: false,
            launcher: LauncherMenu::default(),
            rack_sort: atomik_model::RackSort::Free,
            single_column: false,
            can_undo: true,
            can_redo: false,
            undo_label: None,
            redo_label: None,
            can_edit: false,
            can_paste: false,
            can_combine: false,
            can_uncombine: false,
            can_split_sub: false,
            can_reverb_send: false,
            duck: DuckGate::default(),
            lens: Default::default(),
            song_visible: true,
            piano_roll: false,
            sample_editor: false,
            step_editor: false,
            tab_editor: false,
            chord_sheet: false,
            chord_trainer: false,
            slice_editor: false,
            playing: false,
            recording: false,
            loop_enabled: false,
            metronome: false,
            auto_lanes: false,
            clip_params: false,
            clip_param_mode: atomik_model::WriteMode::Touch,
            pre_count: false,
            practice_speed: 100,
            practice_count_in: 0,
            practice_trainer: false,
            practice_listen: false,
            clock_out: false,
            clock_while_stopped: false,
            follow_clock: false,
            follow_tempo_only: false,
            clock_lock: ClockLock::Normal,
            sample_rate: 48_000,
            midi_resolution: MidiResolution::Native,
            midi_chords: false,
            input_channels: 2,
            output_channels: 2,
            quantize: InputQuantize::OFF,
            console: false,
            console_maximised: false,
            compensation: true,
            align_returns: true,
            send_follow: true,
            link_faders: false,
            console_links: false,
            cpu_meters: false,
            big_meter: false,
            big_meter_detached: false,
            camera: false,
            camera_preview: false,
            tempo_lane: false,
            energy_lane: false,
            key_lane: false,
            chord_lane: false,
            video_row: false,
            marker_strip: false,
            song_overview: false,
            split_arrangement: false,
            inspector: false,
            marker_list: false,
            rack_navigator: true,
            rack: true,
            rack_detached: false,
            console_detached: false,
            browser_detached: false,
            spectrum_eq: false,
            video_window: false,
            recording_meter: false,
            video_overlay: true,
            assistant: false,
            assistant_detached: false,
            fretboard: false,
            fretboard_detached: false,
            fretboard_left_handed: false,
            fretboard_labels: atomik_ui::FretLabels::Notes,
            fretboard_voicing: false,
            sequencer_only: false,
            editor: false,
            archive_busy: false,
            video_busy: false,
            video_clip: false,
            video_audio: false,
            video_audio_keep: false,
            video_import_audio: false,
            video_missing: false,
            export_film: false,
            collect_busy: false,
            default_song: false,
            midi_clip: false,
            midi_track: false,
            midi_song: false,
            tab_export: false,
            sheet_export: false,
            export_song: false,
            export_loop: false,
            export_selection: false,
            export_stems: false,
            org: OrgMenu::default(),
            lane: LaneMenu::default(),
            audio: AudioMenu::default(),
            vca: VcaMenu::default(),
            strip: StripMenu::default(),
            snapshots: SnapshotMenu::default(),
            reference: ReferenceMenu::default(),
            midi: MidiMenu::default(),
            freeze: FreezeMenu::default(),
            follow_selection: false,
            theme: ThemeChoice::Dark,
            app_zoom: 100,
        }
    }

    /// Every app command (a variant of each kind), for the bijection tests.
    fn all_commands() -> Vec<AppCommand> {
        let mut v = vec![
            AppCommand::New,
            AppCommand::Open,
            AppCommand::OpenRecent(0),
            AppCommand::OpenRecent(7),
            AppCommand::ClearRecent,
            AppCommand::NewFromTemplate(0),
            AppCommand::NewFromTemplate(15),
            AppCommand::SaveAsTemplate,
            AppCommand::ShowTemplateFolder,
            AppCommand::SetDefaultSong,
            AppCommand::ResetDefaultSong,
            AppCommand::SongInfo,
            AppCommand::StartScreen,
            AppCommand::SaveVersion,
            AppCommand::Versions,
            AppCommand::RestoreBackup,
            AppCommand::ExportArchive,
            AppCommand::ShareProject,
            AppCommand::ImportArchive,
            AppCommand::CancelArchive,
            AppCommand::CheckFfmpeg,
            AppCommand::PrepareVideo,
            AppCommand::CancelVideo,
            AppCommand::ImportVideo,
            AppCommand::ImportVideoAudio,
            AppCommand::ImportVideoWithAudio,
            AppCommand::KeepVideoAudio,
            AppCommand::RemoveVideo,
            AppCommand::RelinkVideo,
            AppCommand::MoveVideoToPlayhead,
            AppCommand::TrimVideoStart,
            AppCommand::TrimVideoEnd,
            AppCommand::Close,
            AppCommand::Save,
            AppCommand::SaveAs,
            AppCommand::ImportAudio,
            AppCommand::ImportMidi,
            AppCommand::ImportMidiSong,
            AppCommand::ImportDawSong,
            AppCommand::ImportTab,
            AppCommand::ImportTabSong,
            AppCommand::ImportSheet,
            AppCommand::SoundAnalyst,
            AppCommand::RelinkAudio,
            AppCommand::CollectFiles,
            AppCommand::CollectPreview,
            AppCommand::CancelCollect,
            AppCommand::MoveProject,
            AppCommand::ExportPatch,
            AppCommand::ExportMidiClip,
            AppCommand::ExportMidiTrack,
            AppCommand::ExportMidiSong,
            AppCommand::ExportTabMusicXml,
            AppCommand::ExportTabText,
            AppCommand::ExportSheetText,
            AppCommand::ExportTabPdf,
            AppCommand::ExportSheetPdf,
            AppCommand::ExportSongAudio,
            AppCommand::ExportLoopAudio,
            AppCommand::ExportSelectionAudio,
            AppCommand::ExportStems,
            AppCommand::ExportFilm,
            AppCommand::ExportFor(0),
            AppCommand::ExportFor(20),
            AppCommand::DeliveryTargets,
            AppCommand::StressRack,
            AppCommand::StressSong,
            AppCommand::Quit,
            AppCommand::Undo,
            AppCommand::Redo,
            AppCommand::ToggleHistory,
            AppCommand::Cut,
            AppCommand::Copy,
            AppCommand::Paste,
            AppCommand::Duplicate,
            AppCommand::Delete,
            AppCommand::SelectAll,
            AppCommand::Combine,
            AppCommand::Uncombine,
            AppCommand::SplitSub,
            AppCommand::QuantizeApply,
            AppCommand::QuantizeOptions,
            AppCommand::ToggleFlip,
            AppCommand::ZoomIn,
            AppCommand::ZoomOut,
            AppCommand::ZoomReset,
            AppCommand::ToggleBrowser,
            AppCommand::ToggleFileBrowser,
            AppCommand::TogglePianoKeys,
            AppCommand::ToggleTrackPanel,
            AppCommand::ToggleSingleColumn,
            AppCommand::ToggleSong,
            AppCommand::TogglePianoRoll,
            AppCommand::ToggleSampleEditor,
            AppCommand::ToggleStepEditor,
            AppCommand::ToggleTabEditor,
            AppCommand::ToggleChordSheet,
            AppCommand::ToggleChordTrainer,
            AppCommand::ToggleTabOrPianoRoll,
            AppCommand::ToggleFretboard,
            AppCommand::DetachFretboard,
            AppCommand::DetachBigMeter,
            AppCommand::FretboardLeftHanded,
            AppCommand::FretboardVoicing,
            AppCommand::SetFretLabels(atomik_ui::FretLabels::Notes),
            AppCommand::SetFretLabels(atomik_ui::FretLabels::Frets),
            AppCommand::SetFretLabels(atomik_ui::FretLabels::Intervals),
            AppCommand::ToggleSliceEditor,
            AppCommand::NextEditor,
            AppCommand::PreviousEditor,
            AppCommand::ShowPianoRoll,
            AppCommand::ToggleConsoleLinks,
            AppCommand::ToggleCpuMeters,
            AppCommand::ToggleBigMeter,
            AppCommand::ToggleCamera,
            AppCommand::ToggleCameraPreview,
            AppCommand::CalibrateCamera,
            AppCommand::ToggleTempoLane,
            AppCommand::ToggleEnergyLane,
            AppCommand::RefreshEnergyLane,
            AppCommand::ToggleKeyLane,
            AppCommand::ToggleChordLane,
            AppCommand::SetSongKey,
            AppCommand::DetectKey,
            AppCommand::DetectKeyFromAudio,
            AppCommand::DetectChordsFromAudio,
            AppCommand::SeparateStems,
            AppCommand::ToggleVideoRow,
            AppCommand::ToggleMarkerStrip,
            AppCommand::ToggleSongOverview,
            AppCommand::ToggleSplitArrangement,
            AppCommand::ToggleInspector,
            AppCommand::ToggleLauncher,
            AppCommand::LauncherBack,
            AppCommand::LauncherStopAll,
            AppCommand::LauncherRecord,
            AppCommand::LauncherNewScene,
            AppCommand::LauncherStopEmpty,
            AppCommand::LauncherQuantize(atomik_model::LaunchQuantize::Bar),
            AppCommand::LauncherFromArrangement,
            AppCommand::LauncherToArrangement,
            AppCommand::ToggleMarkerList,
            AppCommand::CommandPalette,
            AppCommand::FindParameter,
            AppCommand::FollowSelection,
            AppCommand::ShowParamLane,
            AppCommand::AddMarker,
            AppCommand::AddRangeFromLoop,
            AppCommand::SetEndMarker,
            AppCommand::SetLeftLocator,
            AppCommand::SetRightLocator,
            AppCommand::PreviousMarker,
            AppCommand::NextMarker,
            AppCommand::ToggleConsole,
            AppCommand::MaximiseConsole,
            AppCommand::AddChannel,
            AppCommand::RouteToNewBus,
            AppCommand::RemoveChannel,
            AppCommand::CreateParallel,
            AppCommand::SortChannels(SortKey::Name),
            AppCommand::SortChannels(SortKey::Type),
            AppCommand::SortChannels(SortKey::TrackOrder),
            AppCommand::CreateVca,
            AppCommand::AddToVca(None),
            AppCommand::RemoveFromVca,
            AppCommand::DeleteVca(None),
            AppCommand::TogglePolarity,
            AppCommand::BypassAllInserts,
            AppCommand::CopySettings(SettingsSection::All),
            AppCommand::CopySettings(SettingsSection::Levels),
            AppCommand::CopySettings(SettingsSection::Mutes),
            AppCommand::CopySettings(SettingsSection::Sends),
            AppCommand::CopySettings(SettingsSection::Inserts),
            AppCommand::PasteSettings,
            AppCommand::LockChannel,
            AppCommand::ResetStrip,
            AppCommand::ClearInserts,
            AppCommand::StoreSnapshot,
            AppCommand::UpdateSnapshot(None),
            AppCommand::RecallSnapshot(None),
            AppCommand::RecallNextSnapshot,
            AppCommand::RecallPreviousSnapshot,
            AppCommand::CompareSnapshot(None),
            AppCommand::EndCompare,
            AppCommand::DeleteSnapshot(None),
            AppCommand::ToggleCompensation,
            AppCommand::ToggleReturnAlignment,
            AppCommand::ToggleSendFollow,
            AppCommand::LinkFaders,
            AppCommand::MaskingMap,
            AppCommand::CheckMix,
            AppCommand::LensHeadphones,
            AppCommand::LensSmallSpeaker,
            AppCommand::LensClubSub,
            AppCommand::LensMono,
            AppCommand::BassRead,
            AppCommand::CreateVcaForFolder,
            AppCommand::RouteFolder(None),
            AppCommand::UnrouteFolder,
            AppCommand::RouteVca(None),
            AppCommand::UnrouteVca(None),
            AppCommand::NestVca(None),
            AppCommand::UnnestVca(None),
            AppCommand::MidiLearn,
            AppCommand::MidiMappings,
            AppCommand::LockSurfaces,
            AppCommand::ExportMidiPreset,
            AppCommand::ImportMidiPreset,
            AppCommand::ClearMidiMaps,
            AppCommand::MacroPanel,
            AppCommand::NewMacroBank,
            AppCommand::KickBassCheck,
            AppCommand::CreateInstrument,
            AppCommand::CreateEffect,
            AppCommand::CreatePlayer,
            AppCommand::CreateAudioTrack,
            AppCommand::CreateMixerChannel,
            AppCommand::ToggleRack,
            AppCommand::ToggleRackNavigator,
            AppCommand::SequencerOnly,
            AppCommand::DetachRack,
            AppCommand::DetachConsole,
            AppCommand::DetachBrowser,
            AppCommand::ToggleAssistant,
            AppCommand::AskAssistantSelection,
            AppCommand::DetachAssistant,
            AppCommand::ToggleSpectrumEq,
            AppCommand::ToggleVideo,
            AppCommand::ToggleRecordingMeter,
            AppCommand::ToggleVideoOverlay,
            AppCommand::ToggleEditor,
            AppCommand::GroupTracks,
            AppCommand::UngroupTracks,
            AppCommand::ToggleFolder,
            AppCommand::RenameFolder,
            AppCommand::MoveTrackUp,
            AppCommand::MoveTrackDown,
            AppCommand::RenameTrack,
            AppCommand::TrackComment,
            AppCommand::DeleteTrackAndDevice,
            AppCommand::AddNoteLane,
            AppCommand::RenameNoteLane,
            AppCommand::DeleteNoteLane,
            AppCommand::ToggleLaneMute,
            AppCommand::MergeNoteLanes,
            AppCommand::ExplodeNotes,
            AppCommand::FreezeTrack,
            AppCommand::FreezeTrackToDevice,
            AppCommand::FreezeTail,
            AppCommand::FreezeStrip,
            AppCommand::FreezeCancel,
            AppCommand::UnfreezeTrack,
            AppCommand::UnfreezeTrackKeep,
            AppCommand::BounceInPlace,
            AppCommand::BounceInPlaceMute,
            AppCommand::BounceRange,
            AppCommand::RefreezeTrack,
            AppCommand::DirectRecord,
            AppCommand::SendPlayersToTrack,
            AppCommand::FoldPlayers,
            AppCommand::BypassPlayers,
            AppCommand::WheelGenerate,
            AppCommand::WheelToChordLane,
            AppCommand::WheelToClip,
            AppCommand::BounceClipDry,
            AppCommand::BounceClipToSampler,
            AppCommand::BounceClipToFile,
            AppCommand::BounceChannels,
            AppCommand::BounceChannelsPreFader,
            AppCommand::BounceChannelsDry,
            AppCommand::BounceChannelsMute,
            AppCommand::AddPatternLane,
            AppCommand::PatternLaneToNotes,
            AppCommand::EditTrackControllers,
            AppCommand::AddReverbSend,
            AppCommand::DuckFrom,
            AppCommand::DuckFromPre,
            AppCommand::GentlePump,
            AppCommand::RemoveDucking,
            AppCommand::FoldLanes(true),
            AppCommand::FoldLanes(false),
            AppCommand::AudioReverse,
            AppCommand::InsertBars,
            AppCommand::RemoveBars,
            AppCommand::AutomationIntoClip,
            AppCommand::ClearParamLanes,
            AppCommand::FindRepetition,
            AppCommand::ReverseClipsDefault,
            AppCommand::ReverseClips(true),
            AppCommand::ReverseClips(false),
            AppCommand::AudioNormalise,
            AppCommand::PeakSurgeon,
            AppCommand::AudioStripSilence,
            AppCommand::AudioQuantize,
            AppCommand::AudioWarp,
            AppCommand::AudioWarpTempo,
            AppCommand::AudioWarpPanel,
            AppCommand::AudioToNotes,
            AppCommand::AudioFades(true),
            AppCommand::AudioFades(false),
            AppCommand::AudioClearEnvelope,
            AppCommand::AudioSettings,
            AppCommand::AudioSetup,
            AppCommand::PluginManager,
            AppCommand::PluginSettings,
            AppCommand::RescanMidi,
            AppCommand::RestartAudio,
            AppCommand::ExportDiagnostics,
            AppCommand::ExportDeviceInfo,
            AppCommand::GuidedTour,
            AppCommand::FirstBeatTour,
            AppCommand::HelpMode,
            AppCommand::KeyboardShortcuts,
            AppCommand::Manual,
            AppCommand::Documentation,
            AppCommand::ReportIssue,
            AppCommand::CheckForUpdates,
            AppCommand::AssistantSendLog,
            AppCommand::About,
            AppCommand::AppZoom(ZoomChange::In),
            AppCommand::AppZoom(ZoomChange::Out),
            AppCommand::AppZoom(ZoomChange::Reset),
            AppCommand::FocusWindow(WindowKind::Main),
            AppCommand::FocusWindow(WindowKind::Rack),
            AppCommand::FocusWindow(WindowKind::Console),
            AppCommand::NewSongWindow,
            AppCommand::OpenSongWindow,
            AppCommand::CloseSongWindow,
            AppCommand::NextSong,
            AppCommand::PreviousSong,
            AppCommand::ActivateSong(0),
            AppCommand::ActivateSong(8),
        ];
        for t in ThemeChoice::ALL {
            v.push(AppCommand::SetTheme(t));
        }
        v.push(AppCommand::NextTheme);
        v.push(AppCommand::ThemeManager);
        for mode in [
            atomik_model::RackSort::Free,
            atomik_model::RackSort::PerTrack,
            atomik_model::RackSort::AutoGroup,
        ] {
            v.push(AppCommand::SetRackSort(mode));
        }
        for p in crate::keymap_store::ZOOM_STEPS {
            v.push(AppCommand::AppZoom(ZoomChange::To(p)));
        }
        for rate in [44_100, 48_000, 88_200, 96_000, 192_000] {
            v.push(AppCommand::NewAtRate(rate));
            v.push(AppCommand::ConvertRate(rate));
        }
        for r in MidiResolution::ALL {
            v.push(AppCommand::SetMidiResolution(r));
        }
        v.push(AppCommand::ToggleMidiChords);
        for n in [0, 1, 2, 4, 8, 16, 32] {
            v.push(AppCommand::InputChannels(n));
        }
        for s in MORPH_TIME_ARGS.iter().filter_map(|a| a.parse().ok()) {
            v.push(AppCommand::MorphTime(s));
        }
        for m in MeterMode::ALL {
            v.push(AppCommand::MeterMode(m));
        }
        v.push(AppCommand::MorphSnapshot(None));
        v.push(AppCommand::MorphPreviousSnapshot);
        v.push(AppCommand::SnapshotEffects);
        v.push(AppCommand::ToggleReference);
        v.push(AppCommand::AddReference);
        v.push(AppCommand::NextReference);
        v.push(AppCommand::RemoveReference);
        v.push(AppCommand::ReferenceMatch);
        v.push(AppCommand::ReferencePanel);
        for n in 0..16 {
            v.push(AppCommand::SelectReference(n));
        }
        v.push(AppCommand::ReferenceCue(true));
        v.push(AppCommand::ReferenceCue(false));
        for b in ReferenceBand::ALL {
            v.push(AppCommand::ReferenceBand(b));
        }
        for s in ReferenceSolo::ALL {
            v.push(AppCommand::ReferenceSolo(s));
        }
        for n in [1, 2, 4, 8, 16, 32] {
            v.push(AppCommand::OutputChannels(n));
        }
        for c in atomik_model::RemoteCommand::ALL {
            v.push(AppCommand::MapCommand(c));
        }
        for step in [GainStep::Up, GainStep::Down, GainStep::Reset] {
            v.push(AppCommand::AudioGain(step));
        }
        for i in [0, 1, ARA_EDIT_ARGS.len() - 1] {
            v.push(AppCommand::AraEdit(i));
        }
        v.push(AppCommand::AraOpen);
        v.push(AppCommand::AraRemoveKeep);
        v.push(AppCommand::AraRemove);
        v.push(AppCommand::AraMakeUnique);
        v.push(AppCommand::AraReload);
        for mode in WarpMode::ALL {
            v.push(AppCommand::AudioWarpMode(mode));
        }
        for bars in [1, 2, 4, 8, 16] {
            v.push(AppCommand::AudioWarpBars(bars));
        }
        for step in ScaleStep::ALL {
            v.push(AppCommand::ScaleTempo(step));
        }
        for target in NormaliseTarget::ALL {
            v.push(AppCommand::AudioNormaliseTo(target));
        }
        for choice in RumbleChoice::ALL {
            v.push(AppCommand::RumbleMaker(choice));
        }
        for length in SwellLength::ALL {
            v.push(AppCommand::ReverseReverbPrint(length));
        }
        for choice in TransitionChoice::ALL {
            v.push(AppCommand::AddTransition(choice));
        }
        for step in ChopStep::ALL {
            v.push(AppCommand::ChopClips(step));
        }
        for level in ThinLevel::ALL {
            v.push(AppCommand::CleanupAutomation(level));
        }
        for step in [
            TransposeStep::Up,
            TransposeStep::Down,
            TransposeStep::OctaveUp,
            TransposeStep::OctaveDown,
            TransposeStep::Reset,
        ] {
            v.push(AppCommand::AudioTranspose(step));
        }
        for curve in FadeCurve::ALL {
            v.push(AppCommand::AudioFadeShape(curve));
            v.push(AppCommand::AudioCrossfade(Some(curve)));
        }
        v.push(AppCommand::AudioCrossfade(None));
        for p in [
            HeightPreset::Small,
            HeightPreset::Medium,
            HeightPreset::Large,
            HeightPreset::Fit,
            HeightPreset::Minimise,
        ] {
            v.push(AppCommand::TrackHeight(p));
        }
        for c in [
            CableVisibility::Show,
            CableVisibility::HoverOnly,
            CableVisibility::SelectedOnly,
            CableVisibility::HideAutoRouted,
            CableVisibility::Hide,
        ] {
            v.push(AppCommand::Cables(c));
        }
        for t in [
            TransportAction::Play,
            TransportAction::Stop,
            TransportAction::TogglePlay,
            TransportAction::ReturnToZero,
            TransportAction::TapTempo,
            TransportAction::Dub,
            TransportAction::Alt,
            TransportAction::ToggleLoop,
            TransportAction::ToggleRecord,
            TransportAction::ToggleMetronome,
            TransportAction::ToggleAutoLanes,
            TransportAction::ToggleClipParams,
            TransportAction::ClipParamMode(atomik_model::WriteMode::Overwrite),
            TransportAction::ClipParamMode(atomik_model::WriteMode::Touch),
            TransportAction::ClipParamMode(atomik_model::WriteMode::Latch),
            TransportAction::ClearOverride,
        ] {
            v.push(AppCommand::Transport(t));
        }
        for a in [
            PracticeAction::Speed(25),
            PracticeAction::Speed(50),
            PracticeAction::Speed(75),
            PracticeAction::Speed(100),
            PracticeAction::Speed(150),
            PracticeAction::SpeedUp,
            PracticeAction::SpeedDown,
            PracticeAction::CountIn(0),
            PracticeAction::CountIn(1),
            PracticeAction::CountIn(2),
            PracticeAction::ToggleTrainer,
            PracticeAction::LoopSelection,
            PracticeAction::ToggleListen,
            PracticeAction::ListenInput,
            PracticeAction::ListenCalibrate,
            PracticeAction::ListenClear,
            PracticeAction::ListenOffset(false),
            PracticeAction::ListenOffset(true),
            PracticeAction::ListenThreshold(false),
            PracticeAction::ListenThreshold(true),
        ] {
            v.push(AppCommand::Practice(a));
        }
        for value in [
            TrainerValue::Start,
            TrainerValue::Step,
            TrainerValue::After,
            TrainerValue::Target,
        ] {
            for up in [false, true] {
                v.push(AppCommand::Practice(PracticeAction::Trainer(value, up)));
            }
        }
        v.push(AppCommand::TogglePreCount);
        v.push(AppCommand::ToggleClockOut);
        v.push(AppCommand::ToggleClockWhileStopped);
        v.push(AppCommand::ToggleClockIn);
        v.push(AppCommand::ToggleClockTempoOnly);
        for l in ClockLock::ALL {
            v.push(AppCommand::SetClockLock(l));
        }
        v.push(AppCommand::ToggleChase);
        for q in [
            InputQuantize::OFF,
            InputQuantize::EIGHTH,
            InputQuantize::SIXTEENTH,
        ] {
            v.push(AppCommand::Quantize(q));
        }
        v
    }

    #[test]
    fn command_ids_are_a_bijection_onto_registry_commands() {
        let registry = Registry::bundled();
        let mut seen = Vec::new();
        for c in all_commands() {
            let (id, arg) = c.command_id().expect("every command has an id");
            assert!(registry.validate(id, arg), "{c:?} -> {id} {arg:?}");
            assert_eq!(AppCommand::from_command(id, arg), Some(c), "{id}");
            assert!(!seen.contains(&(id, arg)), "{id} {arg:?} is used twice");
            seen.push((id, arg));
        }
        assert_eq!(
            AppCommand::Transport(TransportAction::Locate(4)).command_id(),
            None,
            "a locate is a pointer action, not a command"
        );
        assert_eq!(AppCommand::from_command("create.nothing", None), None);
        assert_eq!(AppCommand::from_command("view.cables", None), None);
        assert_eq!(
            AppCommand::from_command("view.cables", Some("sideways")),
            None
        );
    }

    #[test]
    fn every_menu_item_maps_to_a_menu_command_of_the_registry() {
        let registry = Registry::bundled();
        let keymap = legacy(Os::Windows);
        for menu in menus(&state(), &keymap) {
            for item in menu.items() {
                let (id, _) = item.command.command_id().expect("menu items have ids");
                let def = registry.get(id).expect("registered");
                assert!(def.menu, "{id} is in a menu so the registry says menu");
                assert!(!def.label.is_empty());
            }
        }
    }

    #[test]
    fn menu_commands_in_the_registry_all_have_a_menu_item() {
        let keymap = legacy(Os::Windows);
        let recent: Vec<String> = (0..8).map(|i| format!("song {i}")).collect();
        let templates: Vec<String> = (0..16).map(|i| format!("template {i}")).collect();
        let songs: Vec<String> = (0..9).map(|i| format!("open song {i}")).collect();
        let list = SongList {
            names: &songs,
            current: 0,
            vcas: &[],
            buses: &[],
            ara_plugins: &[],
            presets: &[],
        };
        let model = menus_with_songs(&state(), &keymap, &recent, &templates, &list);
        let in_menu: Vec<AppCommand> = model
            .iter()
            .flat_map(Menu::items)
            .map(|i| i.command)
            .collect();
        for def in Registry::bundled().commands().iter().filter(|d| d.menu) {
            let any = all_commands()
                .into_iter()
                .filter(|c| c.command_id().is_some_and(|(id, _)| id == def.id))
                .any(|c| in_menu.contains(&c));
            assert!(any, "{} is marked menu but has no item", def.id);
        }
    }

    #[test]
    fn registry_detach_commands_have_menu_items() {
        let keymap = Keymap::bundled(Profile::Standard, Os::Windows);
        let items: Vec<MenuItem> = menus(&state(), &keymap)
            .iter()
            .flat_map(|m| m.items().cloned().collect::<Vec<_>>())
            .collect();
        let registry = Registry::bundled();
        for (id, label, command) in [
            ("view.detach_rack", "Detach Rack", AppCommand::DetachRack),
            (
                "view.detach_console",
                "Detach Mixer",
                AppCommand::DetachConsole,
            ),
        ] {
            assert!(registry.get(id).is_some_and(|d| d.menu), "{id}");
            assert_eq!(command.command_id(), Some((id, None)));
            assert_eq!(AppCommand::from_command(id, None), Some(command));
            let item = items.iter().find(|i| i.command == command).unwrap();
            assert_eq!(item.label, label);
            assert_eq!(
                item.checked,
                Some(false),
                "a check item: native menus cannot relabel"
            );
        }
    }

    /// The `shortcut()` function this file had before the configurable keymap, kept here as the oracle of
    /// the legacy profile: Ctrl or Cmd was the command modifier.
    fn old_shortcut(key: &atomik_ui::Key, modifiers: atomik_ui::Modifiers) -> Option<AppCommand> {
        use atomik_ui::Key;
        if modifiers.alt {
            return None;
        }
        if *key == Key::F(5) && !(modifiers.ctrl || modifiers.meta) {
            return Some(if modifiers.shift {
                AppCommand::MaximiseConsole
            } else {
                AppCommand::ToggleConsole
            });
        }
        let command = modifiers.ctrl || modifiers.meta;
        if *key == Key::Space && command && !modifiers.shift {
            return Some(AppCommand::Transport(TransportAction::ToggleRecord));
        }
        if !command {
            return (*key == Key::Tab && !modifiers.shift).then_some(AppCommand::ToggleFlip);
        }
        let Key::Char(c) = key else {
            return None;
        };
        let shift = modifiers.shift;
        Some(match (c.to_ascii_lowercase(), shift) {
            ('n', false) => AppCommand::New,
            ('o', false) => AppCommand::Open,
            ('s', false) => AppCommand::Save,
            ('s', true) => AppCommand::SaveAs,
            ('q', false) => AppCommand::Quit,
            ('i', false) => AppCommand::ImportAudio,
            ('z', false) => AppCommand::Undo,
            ('z', true) | ('y', _) => AppCommand::Redo,
            ('=' | '+', _) => AppCommand::ZoomIn,
            ('-', false) => AppCommand::ZoomOut,
            ('0', false) => AppCommand::ZoomReset,
            ('b', false) => AppCommand::ToggleBrowser,
            (',', false) => AppCommand::AudioSettings,
            _ => return None,
        })
    }

    /// The legacy profile in the `Global` context, through the router's own resolution.
    fn legacy_shortcut(
        keymap: &Keymap,
        key: &atomik_ui::Key,
        modifiers: atomik_ui::Modifiers,
    ) -> Option<AppCommand> {
        use atomik_ui::keymap::{ContextStack, Resolution};
        match keymap.resolve_event(key, modifiers, &ContextStack::global()) {
            // The file browser, the piano keys and the shortcut list (F1) are new: they are not
            // part of the old function being compared.
            Resolution::Bound(list) => list
                .iter()
                .find_map(|r| AppCommand::from_command(&r.command, r.arg.as_deref()))
                .filter(|c| {
                    !matches!(
                        c,
                        AppCommand::ToggleFileBrowser
                            | AppCommand::KeyboardShortcuts
                            | AppCommand::HelpMode
                            | AppCommand::Manual
                    )
                }),
            _ => None,
        }
    }

    #[test]
    fn the_legacy_profile_reproduces_the_old_shortcut_function_exactly() {
        use atomik_ui::{Key, Modifiers};
        let mut keys: Vec<Key> =
            "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789=+-_,.;/[]"
                .chars()
                .map(Key::Char)
                .collect();
        keys.extend([
            Key::Space,
            Key::Enter,
            Key::Tab,
            Key::Escape,
            Key::Backspace,
            Key::Delete,
            Key::Up,
            Key::Down,
            Key::Left,
            Key::Right,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::F(1),
            Key::F(4),
            Key::F(5),
            Key::F(6),
            Key::F(12),
            Key::Other,
        ]);
        // On Windows and Linux the command modifier is Control; on macOS it is Command. (The
        // old function accepted either everywhere; the new keyboard matching is strict
        // (d), so each OS is compared with its own primary modifier.)
        for os in Os::ALL {
            let keymap = legacy(os);
            for shift in [false, true] {
                for alt in [false, true] {
                    for primary in [false, true] {
                        let mods = Modifiers {
                            shift,
                            alt,
                            ctrl: primary && os != Os::Mac,
                            meta: primary && os == Os::Mac,
                        };
                        for key in &keys {
                            assert_eq!(
                                legacy_shortcut(&keymap, key, mods),
                                old_shortcut(key, mods),
                                "{os:?} {key:?} {mods:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn menu_shortcut_text_is_derived_from_the_keymap_and_the_os() {
        let find = |model: &[Menu], label: &str| {
            model
                .iter()
                .flat_map(Menu::items)
                .find(|i| i.label == label)
                .unwrap()
                .shortcut
                .clone()
        };
        let win = menus(&state(), &legacy(Os::Windows));
        let mac = menus(&state(), &legacy(Os::Mac));
        assert_eq!(
            find(&win, "Save As\u{2026}").as_deref(),
            Some("Ctrl+Shift+S")
        );
        assert_eq!(
            find(&mac, "Save As\u{2026}").as_deref(),
            Some("Cmd+Shift+S")
        );
        assert_eq!(
            find(&win, "Import Audio\u{2026}").as_deref(),
            Some("Ctrl+I")
        );
        assert_eq!(find(&win, "Record").as_deref(), Some("Ctrl+Space"));
        assert_eq!(find(&win, "Redo").as_deref(), Some("Ctrl+Y"));
        assert_eq!(find(&win, "Zoom In").as_deref(), Some("Ctrl+="));
        assert_eq!(find(&win, "Return to Zero").as_deref(), Some("Enter"));
        assert_eq!(find(&win, "Back of Rack").as_deref(), Some("Tab"));
        assert_eq!(find(&win, "Maximise Console").as_deref(), Some("Shift+F5"));
        assert_eq!(find(&win, "Cables: Hide"), None);
        // The standard profile shows its own keys, so a remap changes the menu.
        let reference = Keymap::bundled(Profile::Standard, Os::Mac);
        let model = menus(&state(), &reference);
        assert_eq!(
            find(&model, "Import Audio\u{2026}").as_deref(),
            Some("Cmd+Opt+I")
        );
        assert_eq!(find(&model, "Record").as_deref(), Some("Cmd+Enter"));
        assert_eq!(
            find(&model, "Create Instrument\u{2026}").as_deref(),
            Some("Cmd+I")
        );
        assert_eq!(find(&model, "Rack").as_deref(), Some("F6"));
        assert_eq!(find(&model, "Device Browser").as_deref(), Some("F3"));
    }

    #[test]
    fn no_shortcut_text_is_a_string_literal_in_this_file() {
        let source = include_str!("commands.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        for needle in [
            "\"Ctrl+",
            "\"Cmd+",
            "\"Shift+F",
            "Some(\"F5",
            "Some(\"Tab\"",
        ] {
            assert!(
                !production.contains(needle) || needle == "\"Cmd+",
                "{needle} found: shortcuts come from the keymap"
            );
        }
        assert_eq!(
            production.matches("\"Cmd+\"").count(),
            1,
            "the only literal is the prefix that native_accelerator_text strips"
        );
    }

    #[test]
    fn native_accelerators_follow_the_mac_shortcut_text() {
        assert_eq!(
            native_accelerator_text("Cmd+Shift+S").as_deref(),
            Some("CmdOrCtrl+Shift+S")
        );
        assert_eq!(
            native_accelerator_text("Cmd+Opt+I").as_deref(),
            Some("CmdOrCtrl+Alt+I")
        );
        assert_eq!(native_accelerator_text("Tab"), None);
        assert_eq!(native_accelerator_text("F5"), None);
        assert_eq!(native_accelerator_text("Ctrl+Space"), None);
    }

    #[test]
    fn the_menu_bar_has_its_menus_with_their_items() {
        let m = menus(&state(), &legacy(Os::Windows));
        let titles: Vec<_> = m.iter().map(|m| m.title).collect();
        assert_eq!(
            titles,
            [
                "File",
                "Edit",
                "View",
                "Transport",
                "Mixer",
                "Analyze",
                "Create",
                "Track",
                "Audio",
                "Options",
                "Window",
                "Help"
            ]
        );
        let labels = |i: usize| m[i].items().map(|it| it.label.as_ref()).collect::<Vec<_>>();
        // File, Edit, View, Mixer, Analyze, Track and Audio are long and grouped into
        // submenus: the menu structure goldens pin their content.
        assert_eq!(
            labels(6),
            [
                "Create Instrument\u{2026}",
                "Create Effect\u{2026}",
                "Create Player\u{2026}",
                "Create Audio Track",
                "Create Mixer Channel\u{2026}"
            ]
        );
        assert_eq!(
            labels(9),
            [
                "Click",
                "Pre-count",
                "Input Quantize: Off",
                "Input Quantize: 1/8",
                "Input Quantize: 1/16",
                "Chase Notes",
                "Delay Compensation",
                "Align Returns",
                "MIDI Clock Out",
                "Send Clock While Stopped",
                "Follow MIDI Clock",
                "Follow Tempo Only",
                "Clock Lock: Tight",
                "Clock Lock: Normal",
                "Clock Lock: Loose",
                "Settings\u{2026}",
                "Audio and MIDI Setup\u{2026}",
                "Plugin Manager\u{2026}"
            ]
        );
        assert_eq!(
            labels(10),
            [
                "Main Window",
                "Rack Window",
                "Mixer Window",
                "New Song Window",
                "Open Song in New Window\u{2026}",
                "Close Song Window",
                "Next Song",
                "Previous Song"
            ],
            "the Window menu lists the windows and the song commands"
        );
        assert_eq!(
            labels(11),
            [
                "Command Palette\u{2026}",
                "Guided Tour",
                "First Beat Tour",
                "Help Mode",
                "Keyboard Shortcuts",
                "Manual",
                "Documentation",
                "Report an Issue",
                "Check for Updates",
                "Assistant Send Log",
                "Export Diagnostics\u{2026}",
                "Export Device Parameter List\u{2026}",
                "About Atomik Rack"
            ]
        );
    }

    #[test]
    fn the_window_menu_enables_the_detached_windows_only() {
        let mut on = state();
        let enabled = |s: &MenuState| {
            let m = menus(s, &legacy(Os::Windows));
            let window = m.iter().find(|m| m.title == "Window").unwrap();
            window.items().map(|i| i.enabled).collect::<Vec<_>>()
        };
        assert_eq!(
            enabled(&on),
            [true, false, false, true, true, false, false, false],
            "one song: the song commands that need a second one are off"
        );
        on.rack_detached = true;
        on.console_detached = true;
        assert_eq!(
            enabled(&on),
            [true, true, true, true, true, false, false, false]
        );
    }

    #[test]
    fn the_window_menu_lists_the_open_songs() {
        let names = ["Untitled".to_string(), "Verse.atomik *".to_string()];
        let songs = SongList {
            names: &names,
            current: 1,
            vcas: &[],
            buses: &[],
            ara_plugins: &[],
            presets: &[],
        };
        let m = menus_with_songs(&state(), &legacy(Os::Windows), &[], &[], &songs);
        let window = m.iter().find(|m| m.title == "Window").unwrap();
        let rows: Vec<_> = window
            .items()
            .filter(|i| matches!(i.command, AppCommand::ActivateSong(_)))
            .collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].label.as_ref(), "Untitled");
        assert_eq!(rows[1].label.as_ref(), "Verse.atomik *");
        assert_eq!(rows[0].checked, Some(false));
        assert_eq!(rows[1].checked, Some(true));
        for command in [
            AppCommand::CloseSongWindow,
            AppCommand::NextSong,
            AppCommand::PreviousSong,
        ] {
            assert!(
                window
                    .items()
                    .find(|i| i.command == command)
                    .unwrap()
                    .enabled,
                "{command:?}"
            );
        }
        // More songs than the list has places: the first nine are listed.
        let many: Vec<String> = (0..12).map(|i| format!("Song {i}")).collect();
        let songs = SongList {
            names: &many,
            current: 0,
            vcas: &[],
            buses: &[],
            ara_plugins: &[],
            presets: &[],
        };
        let m = menus_with_songs(&state(), &legacy(Os::Windows), &[], &[], &songs);
        let window = m.iter().find(|m| m.title == "Window").unwrap();
        let listed = window
            .items()
            .filter(|i| matches!(i.command, AppCommand::ActivateSong(_)))
            .count();
        assert_eq!(listed, SONG_ARGS.len());
    }

    #[test]
    fn the_song_commands_have_ids() {
        assert_eq!(
            AppCommand::NewSongWindow.command_id(),
            Some(("window.new_song", None))
        );
        assert_eq!(
            AppCommand::ActivateSong(2).command_id(),
            Some(("window.song", Some("2")))
        );
        assert_eq!(
            AppCommand::from_command("window.song", Some("8")),
            Some(AppCommand::ActivateSong(8))
        );
        assert_eq!(AppCommand::from_command("window.song", Some("9")), None);
        assert_eq!(AppCommand::ActivateSong(9).command_id(), None);
    }

    #[test]
    fn the_edit_menu_names_the_steps_undo_and_redo_run() {
        let mut s = state();
        s.can_undo = true;
        s.can_redo = true;
        s.undo_label = Some("Move Device".into());
        s.redo_label = Some("Add Clip".into());
        let m = menus(&s, &legacy(Os::Windows));
        let edit = m.iter().find(|m| m.title == "Edit").unwrap();
        let labels: Vec<&str> = edit.items().take(2).map(|i| i.label.as_ref()).collect();
        assert_eq!(labels, ["Undo Move Device", "Redo Add Clip"]);
        // Disabled, or without a name, the plain verbs stay.
        s.can_undo = false;
        s.redo_label = None;
        let m = menus(&s, &legacy(Os::Windows));
        let edit = m.iter().find(|m| m.title == "Edit").unwrap();
        let labels: Vec<&str> = edit.items().take(2).map(|i| i.label.as_ref()).collect();
        assert_eq!(labels, ["Undo", "Redo"]);
        assert_eq!(edit.items().next().unwrap().command, AppCommand::Undo);
    }

    #[test]
    fn the_view_menu_checks_the_theme_and_the_zoom_in_use() {
        let mut s = state();
        s.theme = ThemeChoice::Light;
        s.app_zoom = 150;
        let m = menus(&s, &legacy(Os::Windows));
        let view = m.iter().find(|m| m.title == "View").unwrap();
        let checked = |label: &str| {
            view.items()
                .find(|i| i.label.as_ref() == label)
                .unwrap_or_else(|| panic!("no {label}"))
                .checked
        };
        assert_eq!(checked("Light"), Some(true));
        assert_eq!(checked("Dark"), Some(false));
        assert_eq!(checked("150 %"), Some(true));
        assert_eq!(checked("100 %"), Some(false));
    }

    #[test]
    fn the_new_commands_have_ids_and_a_standard_key_for_the_shortcut_list() {
        assert_eq!(
            AppCommand::SetTheme(ThemeChoice::System).command_id(),
            Some(("view.theme", Some("system")))
        );
        assert_eq!(
            AppCommand::from_command("view.app_zoom", Some("in")),
            Some(AppCommand::AppZoom(ZoomChange::In))
        );
        assert_eq!(
            AppCommand::from_command("view.app_zoom", Some("175")),
            Some(AppCommand::AppZoom(ZoomChange::To(175)))
        );
        assert_eq!(AppCommand::from_command("view.app_zoom", Some("90")), None);
        assert_eq!(
            AppCommand::from_command("view.focus_window", Some("mixer")),
            Some(AppCommand::FocusWindow(WindowKind::Console))
        );
        // F1 is the shortcut list in both profiles, as every OS shows it.
        for profile in [Profile::Standard, Profile::Legacy] {
            for os in Os::ALL {
                let keymap = Keymap::bundled(profile, os);
                assert_eq!(
                    AppCommand::KeyboardShortcuts
                        .shortcut_text(&keymap)
                        .as_deref(),
                    Some("F1"),
                    "{profile:?} {os:?}"
                );
            }
        }
    }

    #[test]
    fn the_zoom_steps_walk_the_list_and_stop_at_its_ends() {
        let step = |c: ZoomChange, from: u16| c.apply(from);
        assert_eq!(step(ZoomChange::In, 100), 125);
        assert_eq!(step(ZoomChange::In, 200), 200);
        assert_eq!(step(ZoomChange::Out, 100), 75);
        assert_eq!(step(ZoomChange::Out, 75), 75);
        assert_eq!(step(ZoomChange::Reset, 175), 100);
        assert_eq!(step(ZoomChange::To(150), 75), 150);
        assert_eq!(step(ZoomChange::To(130), 75), 125, "the nearest step");
    }

    #[test]
    fn the_options_menu_reuses_the_commands_of_their_own_menus() {
        let m = menus(&state(), &legacy(Os::Windows));
        let options = &m[9];
        assert_eq!(options.title, "Options");
        let command = |label: &str| {
            options
                .items()
                .find(|i| i.label.as_ref() == label)
                .unwrap_or_else(|| panic!("no {label}"))
                .command
        };
        assert_eq!(
            command("Click"),
            AppCommand::Transport(TransportAction::ToggleMetronome)
        );
        assert_eq!(command("Pre-count"), AppCommand::TogglePreCount);
        assert_eq!(command("Chase Notes"), AppCommand::ToggleChase);
        assert_eq!(
            command("Delay Compensation"),
            AppCommand::ToggleCompensation
        );
        assert_eq!(command("Settings\u{2026}"), AppCommand::AudioSettings);
        // Pre-count has a key in the standard profile and shows it.
        let standard = Keymap::bundled(Profile::Standard, Os::Windows);
        let m = menus(&state(), &standard);
        let pre = m[9]
            .items()
            .find(|i| i.label.as_ref() == "Pre-count")
            .unwrap();
        assert_eq!(pre.shortcut.as_deref(), Some("Ctrl+P"));
        let on = MenuState {
            pre_count: true,
            practice_speed: 100,
            practice_count_in: 0,
            practice_trainer: false,
            practice_listen: false,
            clock_out: false,
            clock_while_stopped: false,
            follow_clock: false,
            follow_tempo_only: false,
            clock_lock: ClockLock::Normal,
            sample_rate: 48_000,
            midi_resolution: MidiResolution::Native,
            midi_chords: false,
            input_channels: 2,
            output_channels: 2,
            ..state()
        };
        let m = menus(&on, &standard);
        let pre = m[9]
            .items()
            .find(|i| i.label.as_ref() == "Pre-count")
            .unwrap();
        assert_eq!(pre.checked, Some(true));
    }

    #[test]
    fn checks_and_enabled_states_follow_the_state() {
        let keymap = legacy(Os::Windows);
        let m = menus(
            &MenuState {
                flip: Flip::Back,
                cables: CableVisibility::HoverOnly,
                browser: true,
                file_browser: false,
                piano_keys: false,
                track_panel: false,
                history_panel: false,
                help_mode: false,
                launcher: LauncherMenu::default(),
                rack_sort: atomik_model::RackSort::Free,
                single_column: false,
                can_undo: false,
                can_redo: true,
                undo_label: None,
                redo_label: None,
                can_edit: true,
                can_paste: false,
                can_combine: false,
                can_uncombine: false,
                can_split_sub: false,
                can_reverb_send: false,
                duck: DuckGate::default(),
                lens: Default::default(),
                song_visible: false,
                piano_roll: true,
                sample_editor: false,
                step_editor: false,
                tab_editor: false,
                chord_sheet: false,
                chord_trainer: false,
                slice_editor: false,
                playing: true,
                recording: false,
                loop_enabled: true,
                metronome: false,
                auto_lanes: false,
                clip_params: false,
                clip_param_mode: atomik_model::WriteMode::Touch,
                pre_count: false,
                practice_speed: 100,
                practice_count_in: 0,
                practice_trainer: false,
                practice_listen: false,
                clock_out: false,
                clock_while_stopped: false,
                follow_clock: false,
                follow_tempo_only: false,
                clock_lock: ClockLock::Normal,
                sample_rate: 48_000,
                midi_resolution: MidiResolution::Native,
                midi_chords: false,
                input_channels: 2,
                output_channels: 2,
                quantize: InputQuantize::EIGHTH,
                console: true,
                console_maximised: false,
                compensation: false,
                align_returns: false,
                send_follow: false,
                link_faders: false,
                console_links: false,
                cpu_meters: false,
                big_meter: false,
                big_meter_detached: false,
                camera: false,
                camera_preview: false,
                tempo_lane: false,
                energy_lane: false,
                key_lane: false,
                chord_lane: false,
                video_row: false,
                marker_strip: false,
                song_overview: false,
                split_arrangement: false,
                inspector: false,
                marker_list: false,
                rack_navigator: true,
                rack: true,
                rack_detached: false,
                console_detached: false,
                browser_detached: false,
                spectrum_eq: false,
                video_window: false,
                recording_meter: false,
                video_overlay: true,
                assistant: false,
                assistant_detached: false,
                fretboard: false,
                fretboard_detached: false,
                fretboard_left_handed: false,
                fretboard_labels: atomik_ui::FretLabels::Notes,
                fretboard_voicing: false,
                sequencer_only: false,
                editor: false,
                archive_busy: false,
                video_busy: false,
                video_clip: false,
                video_audio: false,
                video_audio_keep: false,
                video_import_audio: false,
                video_missing: false,
                export_film: false,
                collect_busy: false,
                default_song: false,
                midi_clip: true,
                midi_track: false,
                midi_song: true,
                tab_export: true,
                sheet_export: true,
                export_song: true,
                export_loop: true,
                export_selection: true,
                export_stems: true,
                org: OrgMenu::default(),
                lane: LaneMenu::default(),
                audio: AudioMenu::default(),
                vca: VcaMenu::default(),
                strip: StripMenu::default(),
                snapshots: SnapshotMenu::default(),
                reference: ReferenceMenu::default(),
                midi: MidiMenu::default(),
                freeze: FreezeMenu {
                    tail: true,
                    mute_channels: true,
                    ..FreezeMenu::default()
                },
                follow_selection: false,
                theme: ThemeChoice::Dark,
                app_zoom: 100,
            },
            &keymap,
        );
        let find = |label: &str| {
            m.iter()
                .flat_map(|m| m.items())
                .find(|i| i.label == label)
                .unwrap()
                .clone()
        };
        assert_eq!(find("Back of Rack").checked, Some(true));
        assert_eq!(find("Cables: Show").checked, Some(false));
        assert_eq!(find("Cables: Hover").checked, Some(true));
        assert_eq!(find("Cables: Hide").checked, Some(false));
        assert_eq!(find("Device Browser").checked, Some(true));
        assert_eq!(find("Arrangement").checked, Some(false));
        assert_eq!(find("Piano Roll").checked, Some(true));
        assert_eq!(find("Sample Editor").checked, Some(false));
        assert_eq!(find("Play / Stop").checked, Some(true));
        assert_eq!(find("Loop").checked, Some(true));
        assert_eq!(find("Input Quantize: 1/8").checked, Some(true));
        assert_eq!(find("Input Quantize: Off").checked, Some(false));
        assert!(!find("Undo").enabled);
        assert!(find("Redo").enabled);
        assert_eq!(find("Save").checked, None);
        assert_eq!(find("Console").checked, Some(true));
        assert_eq!(find("Maximise Console").checked, Some(false));
        assert_eq!(find("Delay Compensation").checked, Some(false));
        let front = menus(&state(), &keymap);
        let back = front[2].items().next().unwrap();
        assert_eq!(back.checked, Some(false));
        assert_eq!(back.shortcut.as_deref(), Some("Tab"));
    }

    #[test]
    fn a_menu_item_with_an_argument_shows_only_its_own_binding() {
        use atomik_ui::keymap::UserKeymap;
        let (user, _) = UserKeymap::from_json(
            r#"{"bindings":[{"command":"view.cables","arg":"hide","context":"global","chords":["Cmd+Alt+H"]}]}"#,
        )
        .unwrap();
        let built = user.build(Profile::Legacy, Os::Windows);
        assert_eq!(
            AppCommand::Cables(CableVisibility::Hide)
                .shortcut_text(&built.keymap)
                .as_deref(),
            Some("Ctrl+Alt+H")
        );
        assert_eq!(
            AppCommand::Cables(CableVisibility::Show).shortcut_text(&built.keymap),
            None
        );
    }
}
