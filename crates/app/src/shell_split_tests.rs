//! The split arrangement in the shell: the View command and its saved state, the routing of the
//! pointer to the pane it is over, and one undo history for edits made in either pane.

use super::*;
use crate::session::NullBackend;
use atomik_model::{Clip, ClipContent, ClipId, Command, DeviceKey, Note, SongCommand};
use atomik_ui::PointerButton;
use atomik_ui::arrangement::SplitPane;
use atomik_ui::keymap::Os;

const BAR: i64 = 4 * 15_360;
const SYNTH: &str = "atomik.poly-synth";

fn shell_with(ui_state: Option<&str>) -> Shell<NullBackend> {
    let dir = std::env::temp_dir().join(format!(
        "atomik-split-ui-{}-{}",
        std::process::id(),
        ui_state.map_or(0, str::len)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("ui-state.json");
    if let Some(text) = ui_state {
        std::fs::write(&path, text).unwrap();
    }
    let session = LiveSession::new(NullBackend, AudioSettings::default(), false);
    let mut s = Shell::new(
        AppCore::new(session),
        ShellOptions {
            os: Some(Os::Windows),
            profile: None,
            in_window_menu: true,
            settings_path: None,
            ui_state_path: Some(path),
            library_path: None,
            library_root: None,
        },
    );
    s.handle(&UiEvent::ScaleChanged(1.0));
    s.handle(&UiEvent::Resize(Size::new(1200.0, 900.0)));
    let _ = std::fs::remove_dir_all(&dir);
    s
}

/// A shell split in two with a synth track holding one clip.
fn split_shell() -> Shell<NullBackend> {
    let mut s = shell_with(None);
    let key = DeviceKey("a".into());
    s.core_mut()
        .apply_command(Command::AddDevice {
            index: usize::MAX,
            type_id: SYNTH.to_string(),
            key: Some(key.clone()),
        })
        .unwrap();
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddTrack {
            device: key.clone(),
        }))
        .unwrap();
    let clip = Clip {
        id: ClipId(0),
        start: BAR,
        length: 2 * BAR,
        offset: 0,
        loop_length: None,
        muted: false,
        scale: None,
        param_lanes: Vec::new(),
        midi: Default::default(),
        groove: None,
        follow_song_key: true,
        pattern_offset: 0,
        controllers: Vec::new(),
        name: None,
        color: None,
        grid: None,
        content: ClipContent::Notes(vec![Note::new(0, 7680, 60, 0.8)].into()),
    };
    s.core_mut()
        .apply_command(Command::Song(SongCommand::AddClip {
            device: key,
            lane: 0,
            clip,
        }))
        .unwrap();
    s.execute(AppCommand::ToggleSplitArrangement);
    s
}

fn pointer(s: &mut Shell<NullBackend>, events: &[UiEvent]) {
    for ev in events {
        s.handle(ev);
    }
}

fn mv(pos: Point) -> UiEvent {
    UiEvent::PointerMove {
        pos,
        modifiers: Default::default(),
    }
}

fn down(pos: Point) -> UiEvent {
    UiEvent::PointerDown {
        pos,
        button: PointerButton::Primary,
        modifiers: Default::default(),
        clicks: 1,
    }
}

fn up(pos: Point) -> UiEvent {
    UiEvent::PointerUp {
        pos,
        button: PointerButton::Primary,
        modifiers: Default::default(),
    }
}

fn move_to(s: &mut Shell<NullBackend>, pane: SplitPane) {
    let r = s.core().arrangement().pane_rect(pane);
    pointer(s, &[mv(Point::new(r.x0 + 500.0, r.y0 + 20.0))]);
}

fn drag_clip(s: &mut Shell<NullBackend>, by: f64) {
    let id = s.core().doc().song.tracks[0].lanes[0].clips[0].id;
    let c = s.core().arrangement().clip_rect(id).unwrap().center();
    let to = Point::new(c.x + by, c.y);
    pointer(s, &[mv(c), down(c), mv(to), up(to)]);
}

fn start_of_clip(s: &Shell<NullBackend>) -> i64 {
    s.core().doc().song.tracks[0].lanes[0].clips[0].start
}

#[test]
fn the_command_splits_the_arrangement_and_the_state_is_saved() {
    let mut s = shell_with(None);
    assert!(!s.core().arrangement().split_visible());
    assert!(!s.ui_state().show_split_arrangement && !s.menu_state().split_arrangement);
    assert_eq!(
        AppCommand::from_command("view.toggle_split_arrangement", None),
        Some(AppCommand::ToggleSplitArrangement)
    );
    assert_eq!(
        AppCommand::from_command("view.toggle_split_arrangement", None),
        Some(AppCommand::ToggleSplitArrangement)
    );
    s.execute(AppCommand::ToggleSplitArrangement);
    assert!(s.core().arrangement().split_visible());
    assert!(s.ui_state().show_split_arrangement && s.menu_state().split_arrangement);
    s.execute(AppCommand::ToggleSplitArrangement);
    assert!(!s.core().arrangement().split_visible() && !s.ui_state().show_split_arrangement);
}

#[test]
fn the_split_and_the_divider_are_restored_at_start() {
    let s = shell_with(Some(
        r#"{"show_split_arrangement": true, "split_fraction": 0.3}"#,
    ));
    let a = s.core().arrangement();
    assert!(a.split_visible());
    assert!((a.split_fraction() - 0.3).abs() < 1e-12);
    let top = a.pane_rect(SplitPane::Top);
    let bottom = a.pane_rect(SplitPane::Bottom);
    assert!(top.height() < bottom.height());
}

#[test]
fn the_divider_position_is_saved_when_it_moves() {
    let mut s = shell_with(Some(r#"{"show_split_arrangement": true}"#));
    let div = s.core().arrangement().divider_rect().unwrap();
    let to = Point::new(div.center().x, div.center().y + 60.0);
    pointer(
        &mut s,
        &[mv(div.center()), down(div.center()), mv(to), up(to)],
    );
    let saved = s.ui_state().split_fraction;
    assert!(saved > 0.5, "the divider went down: {saved}");
    assert!((saved - s.core().arrangement().split_fraction()).abs() < 1e-12);
}

#[test]
fn the_pointer_picks_the_pane_and_both_see_the_same_song() {
    let mut s = split_shell();
    move_to(&mut s, SplitPane::Top);
    assert_eq!(s.core().arrangement().active_pane(), SplitPane::Top);
    move_to(&mut s, SplitPane::Bottom);
    assert_eq!(s.core().arrangement().active_pane(), SplitPane::Bottom);
    assert!(s.core().arrangement().clip_rect(ClipId(1)).is_some());
    move_to(&mut s, SplitPane::Top);
    assert!(s.core().arrangement().clip_rect(ClipId(1)).is_some());
}

#[test]
fn an_edit_in_either_pane_is_one_step_of_one_undo_history() {
    let mut s = split_shell();
    let start = start_of_clip(&s);
    move_to(&mut s, SplitPane::Top);
    drag_clip(&mut s, 40.0);
    let first = start_of_clip(&s);
    assert_ne!(first, start, "the drag in the upper pane moved the clip");
    move_to(&mut s, SplitPane::Bottom);
    drag_clip(&mut s, 40.0);
    let second = start_of_clip(&s);
    assert_ne!(second, first, "the drag in the lower pane moved it again");
    assert!(s.core_mut().undo());
    assert_eq!(
        start_of_clip(&s),
        first,
        "one undo takes back the last edit"
    );
    assert!(s.core_mut().undo());
    assert_eq!(start_of_clip(&s), start);
    assert!(s.core_mut().redo() && s.core_mut().redo());
    assert_eq!(start_of_clip(&s), second);
}

#[test]
fn the_selection_is_shared_between_the_panes() {
    let mut s = split_shell();
    move_to(&mut s, SplitPane::Top);
    let id = s.core().doc().song.tracks[0].lanes[0].clips[0].id;
    let c = s.core().arrangement().clip_rect(id).unwrap().center();
    pointer(&mut s, &[down(c), up(c)]);
    assert_eq!(s.core().arrangement().selected_clips(), vec![id]);
    move_to(&mut s, SplitPane::Bottom);
    assert_eq!(s.core().arrangement().selected_clips(), vec![id]);
}

#[test]
fn the_song_overview_command_shows_the_strip_in_the_editors_too() {
    let mut s = shell_with(Some(r#"{"show_song_overview": false}"#));
    assert!(!s.core().piano_roll().overview_visible());
    assert!(!s.core().audio_editor().overview_visible());
    s.execute(AppCommand::ToggleSongOverview);
    assert!(s.core().arrangement().song_overview_visible());
    assert!(s.core().piano_roll().overview_visible());
    assert!(s.core().audio_editor().overview_visible());
    s.execute(AppCommand::ToggleSongOverview);
    assert!(!s.core().piano_roll().overview_visible());
    assert!(!s.core().audio_editor().overview_visible());
    let s = shell_with(Some(r#"{"show_song_overview": true}"#));
    assert!(s.core().piano_roll().overview_visible());
    assert!(s.core().audio_editor().overview_visible());
}
