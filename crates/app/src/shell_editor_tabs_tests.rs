//! The editor tabs end to end in the shell: the row and the height it takes, greyed tabs and
//! their reasons, a click on each tab, Escape back to the piano roll from each editor (and
//! Escape used first by what the editor holds), and the cycle commands.

use super::*;
use crate::session::NullBackend;
use atomik_audio_file::AudioData;
use atomik_model::{Command, DeviceKey};
use atomik_ui::keymap::script::event_for;
use atomik_ui::{EDITOR_TABS_HEIGHT, EditorTab, ImportTarget};
use std::path::PathBuf;

const OS: Os = Os::Windows;

fn shell() -> Shell<NullBackend> {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(OS),
            profile: Some(Profile::Standard),
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 1000.0)));
    s.core_mut()
        .open_str(include_str!("../../../examples/projects/demo.atomik"), None)
        .unwrap();
    s
}

fn tap(s: &mut Shell<NullBackend>, chord: &str) {
    let (k, modifiers) = event_for(OS, chord).unwrap();
    for pressed in [true, false] {
        s.handle(&UiEvent::Key {
            key: k.clone(),
            modifiers,
            pressed,
        });
    }
}

fn add(s: &mut Shell<NullBackend>, type_id: &str, key: &str) {
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: type_id.into(),
            key: Some(DeviceKey(key.into())),
        })
        .unwrap();
}

/// A shell whose song also has a drum machine, a sampler, a loop slicer and a selected audio
/// clip: every tab can open.
fn full_shell() -> Shell<NullBackend> {
    let mut s = shell();
    add(&mut s, "atomik.drum-machine", "drm");
    add(&mut s, "atomik.sampler", "smp");
    add(&mut s, "atomik.loop-slicer", "slc");
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path: PathBuf =
        std::env::temp_dir().join(format!("atomik-editor-tabs-{}-{n}.wav", std::process::id()));
    let data: Vec<f32> = (0..24_000)
        .map(|i| (i % 100) as f32 / 100.0 - 0.5)
        .collect();
    atomik_audio_file::write_wav_f32(&path, &AudioData::new(48_000, vec![data]).unwrap()).unwrap();
    s.core_mut()
        .import_audio(vec![path], ImportTarget::NewTracks, 0);
    s.core_mut().wait_background();
    let audio = s
        .core()
        .doc()
        .song
        .tracks
        .iter()
        .flat_map(|t| t.lanes.iter().flat_map(|l| l.clips.iter()))
        .find(|c| c.content.is_audio())
        .map(|c| c.id)
        .expect("the imported audio clip");
    s.core_mut().arrangement_mut().set_selected_clips(&[audio]);
    s
}

fn tab_centre(s: &mut Shell<NullBackend>, tab: EditorTab) -> Point {
    s.sync_editor_tabs();
    s.editor_tabs
        .tab_rects()
        .into_iter()
        .find(|(_, item)| item.tab == tab)
        .map(|(r, _)| r.center())
        .expect("the tab is in the row")
}

fn click(s: &mut Shell<NullBackend>, pos: Point) {
    for event in [
        UiEvent::PointerDown {
            pos,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
            clicks: 1,
        },
        UiEvent::PointerUp {
            pos,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        },
    ] {
        s.handle(&event);
    }
}

fn enabled(s: &Shell<NullBackend>, tab: EditorTab) -> bool {
    s.editor_tab_items()
        .iter()
        .find(|i| i.tab == tab)
        .is_some_and(|i| i.enabled)
}

#[test]
fn the_row_shows_with_an_editor_and_takes_its_height_from_the_editor() {
    let mut s = shell();
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    assert!(s.editor_tabs_rect().is_none(), "no editor, no row");
    s.execute(AppCommand::ToggleTabEditor);
    let song = s.layout().song.expect("the song area");
    let row = s.editor_tabs_rect().expect("the row");
    assert_eq!(row.y0, song.y0);
    assert!((row.height() - EDITOR_TABS_HEIGHT).abs() < 1e-9);
    // The editor lays out below the row and fills the rest of the song area.
    s.handle(&UiEvent::PointerMove {
        pos: Point::new(600.0, 700.0),
        modifiers: Modifiers::NONE,
    });
    let bounds = s.core().tab_editor().bounds();
    assert!((bounds.y0 - row.y1).abs() < 1e-9, "{bounds:?} {row:?}");
    assert!((bounds.y1 - song.y1).abs() < 1e-9);
    // The piano roll gets the same place; the pane's rectangle is the editor's.
    s.execute(AppCommand::ToggleTabOrPianoRoll);
    s.handle(&UiEvent::PointerMove {
        pos: Point::new(600.0, 700.0),
        modifiers: Modifiers::NONE,
    });
    assert!((s.core().piano_roll().bounds().y0 - row.y1).abs() < 1e-9);
    assert_eq!(
        s.pane_rect(Pane::PianoRoll).map(|(_, r)| r.y0),
        Some(row.y1)
    );
    // Closing the editor gives the arrangement the whole area back.
    s.core_mut().close_piano_roll();
    assert!(s.editor_tabs_rect().is_none());
    assert_eq!(s.pane_rect(Pane::Arrangement).map(|(_, r)| r), Some(song));
}

#[test]
fn a_tab_that_cannot_open_is_greyed_and_says_what_to_add() {
    let mut s = shell();
    s.execute(AppCommand::ToggleTabEditor);
    assert!(enabled(&s, EditorTab::PianoRoll));
    assert!(enabled(&s, EditorTab::Tab));
    assert!(enabled(&s, EditorTab::Chords));
    assert!(enabled(&s, EditorTab::Trainer));
    for tab in [
        EditorTab::Steps,
        EditorTab::Sample,
        EditorTab::Slices,
        EditorTab::Audio,
    ] {
        assert!(!enabled(&s, tab), "{tab:?}");
    }
    let reason = |s: &mut Shell<NullBackend>, tab| {
        let pos = tab_centre(s, tab);
        s.editor_tabs_help(pos).map(|h| h.text.to_string())
    };
    assert_eq!(
        reason(&mut s, EditorTab::Audio).as_deref(),
        Some("Select an audio clip to open the audio clip editor")
    );
    assert_eq!(
        reason(&mut s, EditorTab::Steps).as_deref(),
        Some("Add a drum machine to open the step editor")
    );
    assert_eq!(
        reason(&mut s, EditorTab::Chords).as_deref(),
        Some("Show the chord sheet")
    );
    // A click on a greyed tab does nothing.
    let pos = tab_centre(&mut s, EditorTab::Steps);
    click(&mut s, pos);
    assert_eq!(s.lower_pane(), Pane::TabEditor);
    // The tooltip system finds the same text for the pointer on the tab.
    assert_eq!(
        s.help_lookup(WindowKind::Main, pos, false)
            .map(|h| h.text.to_string())
            .as_deref(),
        Some("Add a drum machine to open the step editor")
    );
}

#[test]
fn a_click_on_each_tab_opens_that_editor() {
    let mut s = full_shell();
    s.execute(AppCommand::ToggleTabEditor);
    let clip = s.core().tab_editor_clip().expect("a clip");
    let cases = [
        (EditorTab::PianoRoll, Pane::PianoRoll),
        (EditorTab::Chords, Pane::ChordSheet),
        (EditorTab::Trainer, Pane::ChordTrainer),
        (EditorTab::Steps, Pane::StepEditor),
        (EditorTab::Sample, Pane::SampleEditor),
        (EditorTab::Slices, Pane::SliceEditor),
        (EditorTab::Audio, Pane::AudioEditor),
        (EditorTab::Tab, Pane::TabEditor),
    ];
    for (tab, pane) in cases {
        assert!(enabled(&s, tab), "{tab:?}");
        let pos = tab_centre(&mut s, tab);
        click(&mut s, pos);
        assert_eq!(s.lower_pane(), pane, "{tab:?}");
        assert_eq!(s.focus(), pane, "{tab:?} has the keys");
        assert_eq!(s.core().current_editor_tab(), Some(tab));
        let lit: Vec<_> = s
            .editor_tab_items()
            .into_iter()
            .filter(|i| i.open)
            .map(|i| i.tab)
            .collect();
        assert_eq!(lit, vec![tab], "only the open tab is lit");
    }
    // The note clip went with the switch between the note editors.
    assert_eq!(s.core().tab_editor_clip(), Some(clip));
}

#[test]
fn the_note_clip_is_kept_when_switching_between_note_editors() {
    let mut s = shell();
    s.execute(AppCommand::ToggleTabEditor);
    let clip = s.core().tab_editor_clip().expect("a clip");
    assert!(s.open_editor_tab(EditorTab::PianoRoll));
    assert_eq!(s.core().piano_roll_clip(), Some(clip));
    assert!(!s.core().tab_editor_open());
    assert!(s.open_editor_tab(EditorTab::Tab));
    assert_eq!(s.core().tab_editor_clip(), Some(clip));
    assert!(
        !s.open_editor_tab(EditorTab::Sample),
        "no sampler: the tab editor stays"
    );
    assert_eq!(s.lower_pane(), Pane::TabEditor);
}

#[test]
fn escape_returns_to_the_piano_roll_from_every_other_editor() {
    let mut s = full_shell();
    s.execute(AppCommand::ToggleTabEditor);
    let clip = s.core().tab_editor_clip().expect("a clip");
    for tab in [
        EditorTab::Tab,
        EditorTab::Chords,
        EditorTab::Trainer,
        EditorTab::Steps,
        EditorTab::Sample,
        EditorTab::Slices,
        EditorTab::Audio,
    ] {
        assert!(s.open_editor_tab(tab), "{tab:?}");
        assert_ne!(s.lower_pane(), Pane::PianoRoll);
        tap(&mut s, "Escape");
        assert_eq!(s.lower_pane(), Pane::PianoRoll, "Esc from {tab:?}");
        assert_eq!(s.focus(), Pane::PianoRoll, "the roll has the keys");
        assert!(s.core().piano_roll_open());
        let _ = clip;
    }
    // From the piano roll Esc closes it as before: the arrangement shows.
    tap(&mut s, "Escape");
    assert_eq!(s.lower_pane(), Pane::Arrangement);
}

#[test]
fn escape_ends_what_the_editor_holds_before_it_goes_back() {
    let mut s = shell();
    s.execute(AppCommand::ToggleTabEditor);
    s.set_focus(Pane::TabEditor);
    // A fret being typed is the editor's: the first Escape ends it, the next goes back.
    tap(&mut s, "5");
    assert!(s.core().tab_editor().escape_pending());
    tap(&mut s, "Escape");
    assert_eq!(
        s.lower_pane(),
        Pane::TabEditor,
        "the first Esc ended the fret"
    );
    assert!(!s.core().tab_editor().escape_pending());
    tap(&mut s, "Escape");
    assert_eq!(s.lower_pane(), Pane::PianoRoll);

    // A selected slice is cleared first by the slice editor.
    let mut s = full_shell();
    s.execute(AppCommand::ToggleSliceEditor);
    s.core_mut().slice_editor_mut().set_selected_slice(Some(0));
    if s.core().slice_editor().selected_slice().is_some() {
        tap(&mut s, "Escape");
        assert_eq!(s.lower_pane(), Pane::SliceEditor);
        tap(&mut s, "Escape");
        assert_eq!(s.lower_pane(), Pane::PianoRoll);
    }
}

#[test]
fn escape_with_no_note_clip_keeps_the_old_behaviour() {
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(OS),
            profile: Some(Profile::Standard),
            in_window_menu: true,
            settings_path: None,
            ui_state_path: None,
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 1000.0)));
    add(&mut s, "atomik.drum-machine", "drm");
    s.execute(AppCommand::ToggleStepEditor);
    assert_eq!(s.lower_pane(), Pane::StepEditor);
    tap(&mut s, "Escape");
    assert_eq!(s.lower_pane(), Pane::Arrangement, "no clip to go back to");
}

#[test]
fn the_cycle_commands_visit_the_tabs_that_can_open() {
    let mut s = shell();
    s.execute(AppCommand::ToggleTabEditor);
    // Enabled in the demo: Piano Roll, Tab, Chords, Trainer (in the row's order).
    let mut seen = Vec::new();
    for _ in 0..4 {
        s.execute(AppCommand::NextEditor);
        seen.push(s.core().current_editor_tab().expect("an editor"));
    }
    assert_eq!(
        seen,
        [
            EditorTab::Chords,
            EditorTab::Trainer,
            EditorTab::PianoRoll,
            EditorTab::Tab
        ]
    );
    s.execute(AppCommand::PreviousEditor);
    assert_eq!(s.core().current_editor_tab(), Some(EditorTab::PianoRoll));
    s.execute(AppCommand::PreviousEditor);
    assert_eq!(s.core().current_editor_tab(), Some(EditorTab::Trainer));
}

#[test]
fn the_cycle_keys_and_back_to_the_piano_roll_are_commands() {
    let mut s = shell();
    s.execute(AppCommand::ToggleTabEditor);
    tap(&mut s, "Cmd+Tab");
    assert_eq!(s.core().current_editor_tab(), Some(EditorTab::Chords));
    tap(&mut s, "Cmd+Shift+Tab");
    assert_eq!(s.core().current_editor_tab(), Some(EditorTab::Tab));
    s.execute(AppCommand::ShowPianoRoll);
    assert_eq!(s.lower_pane(), Pane::PianoRoll);
    // From the arrangement the command opens the roll on the default clip.
    s.core_mut().close_piano_roll();
    assert_eq!(s.lower_pane(), Pane::Arrangement);
    s.execute(AppCommand::ShowPianoRoll);
    assert_eq!(s.lower_pane(), Pane::PianoRoll);
}
