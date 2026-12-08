//! The Workflow tab of the settings dialog: the workflow
//! preferences that live in `workflow.json`. Each is a labelled switch; nothing is saved until
//! the dialog's **Apply**.

use crate::keyboard_tab::{FOOTER, PAD, TITLE, TabOutcome};
use crate::keymap_store::WorkflowPrefs;
use atomik_ui::kurbo::{Point, Rect, RoundedRect};
use atomik_ui::{Align, Canvas, CanvasExt, Key, PointerButton, TextRun, Theme, UiEvent};
use std::path::PathBuf;

const ROW: f64 = 40.0;
const GAP: f64 = 2.0;
const BUTTON_W: f64 = 84.0;
/// Rows of the tab: eight switches, two folders, autosave and five steppers.
const ROWS: f64 = 16.0;
/// Height of everything the tab shows, under its title: the rows and the note.
pub(crate) const CONTENT_HEIGHT: f64 = ROWS * (ROW + GAP) + 60.0;
/// Pixels one wheel notch moves the content.
const SCROLL_STEP: f64 = 40.0;

/// `text` with its head cut when longer than [`PATH_CHARS`] characters.
fn shorten(text: &str) -> String {
    let count = text.chars().count();
    if count <= PATH_CHARS {
        return text.to_string();
    }
    let tail: String = text.chars().skip(count - (PATH_CHARS - 1)).collect();
    format!("…{tail}")
}

/// Which preference a switch edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pref {
    /// Auto-route new devices.
    AutoRoute,
    /// Create keeps the browser open.
    CreateKeepsBrowserOpen,
    /// Follow song while playing.
    FollowSong,
    /// Automation follows the selection.
    FollowSelection,
    /// Buttons show a help tooltip.
    ShowTooltips,
    /// Start with the song that was open last time.
    OpenLastProject,
    /// Stop returns to where playback started.
    ReturnToStart,
    /// The start screen shows when the app starts without a song.
    ShowStartScreen,
}

/// One switch.
#[derive(Debug, Clone, PartialEq)]
pub struct Toggle {
    /// The whole clickable line.
    pub rect: Rect,
    /// The preference.
    pub pref: Pref,
    /// Its label.
    pub label: &'static str,
    /// One line saying what it does.
    pub description: &'static str,
    /// The switch is on.
    pub on: bool,
}

/// The library folder row: the folder in use and its two buttons.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryRow {
    /// The whole row.
    pub rect: Rect,
    /// The folder as shown (shortened from the left), or the note that the default is used.
    pub path: String,
    /// **Choose...**: asks the platform for a folder.
    pub choose: Rect,
    /// **Default**: goes back to the default folder.
    pub default: Rect,
}

/// The autosave row: the period and the button that steps through the choices.
#[derive(Debug, Clone, PartialEq)]
pub struct AutosaveRow {
    /// The whole row.
    pub rect: Rect,
    /// The period as shown (`Off`, `5 min`).
    pub value: String,
    /// The button that steps to the next choice.
    pub button: Rect,
}

/// Which setting a [`CycleRow`] steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cycle {
    /// What a finished MIDI take does with the clips already on its lane.
    RecordMode,
    /// What a note edit does with notes that start past their clip's end.
    KeepEvents,
    /// Which imported audio files are warped to the song tempo.
    WarpImports,
    /// Where audio files dropped into the arrangement start.
    ImportPlacement,
    /// Which track File > Import Audio puts files on.
    ImportDestination,
    /// Where File > Import Audio starts the files.
    ImportPosition,
    /// The stretch mode a clip warped on import gets.
    ImportWarpMode,
    /// Whether the tempo of an imported file is detected.
    ImportDetectTempo,
    /// How the master keyboard picks its track.
    MasterKeyboard,
    /// Which octave number middle C carries in note names.
    MiddleC,
    /// Which foci of the open songs go to the song you work in.
    FocusFollows,
}

/// A row with a button that steps through the choices of a setting.
#[derive(Debug, Clone, PartialEq)]
pub struct CycleRow {
    /// The whole row.
    pub rect: Rect,
    /// The setting.
    pub which: Cycle,
    /// Its label.
    pub label: &'static str,
    /// What it does, wrapped left of the button.
    pub description: &'static str,
    /// How many lines the description takes (the row grows by a line for each past the first).
    pub lines: usize,
    /// How wide the description may be, left of the button.
    pub text_width: f64,
    /// The current choice as shown.
    pub value: String,
    /// The button that steps to the next choice.
    pub button: Rect,
}

/// The autosave periods the button steps through, in minutes (0 is off).
const AUTOSAVE_CHOICES: [u32; 7] = [0, 1, 2, 5, 10, 15, 30];

/// The choice after `minutes`; a value that is not a choice starts the cycle over at off.
fn next_autosave(minutes: u32) -> u32 {
    AUTOSAVE_CHOICES
        .iter()
        .position(|&m| m == minutes)
        .map_or(0, |i| AUTOSAVE_CHOICES[(i + 1) % AUTOSAVE_CHOICES.len()])
}

/// Height of a description line past the first.
const LINE: f64 = 14.0;
/// A generous estimate of a description character's width (11 px text), so the rows the
/// layout makes room for are never fewer than the measured wrap needs.
const DESCRIPTION_ADVANCE: f64 = 6.0;

/// The lines `text` takes at `width` by the estimated character width, breaking at spaces.
fn estimated_lines(text: &str, width: f64) -> usize {
    let max = ((width / DESCRIPTION_ADVANCE).floor() as usize).max(8);
    let mut lines = 1;
    let mut len = 0;
    for word in text.split_whitespace() {
        let w = word.chars().count();
        if len > 0 && len + 1 + w > max {
            lines += 1;
            len = w;
        } else {
            len += if len > 0 { w + 1 } else { w };
        }
    }
    lines
}

/// `text` in the reader's language, broken at spaces into at most `max` lines of `width` (the
/// last one takes what is left), measured on the canvas. The lines are already translated, to
/// be drawn verbatim.
fn wrap_description(canvas: &mut dyn Canvas, text: &str, width: f64, max: usize) -> Vec<String> {
    let text = atomik_ui::i18n::t(text);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        let fits = canvas.text_width(&TextRun::verbatim(
            tried.as_str(),
            Point::ZERO,
            11.0,
            atomik_ui::peniko::Color::WHITE,
        )) <= width;
        if fits || line.is_empty() || lines.len() + 1 >= max.max(1) {
            line = tried;
        } else {
            lines.push(std::mem::take(&mut line));
            line = word.to_owned();
        }
    }
    lines.push(line);
    lines
}

/// Longest folder text shown, in characters; a longer path keeps its tail.
const PATH_CHARS: usize = 44;

/// Where the tab's parts are.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkflowLayout {
    /// The switches, top to bottom.
    pub toggles: Vec<Toggle>,
    /// The library folder row under them.
    pub library: LibraryRow,
    /// The scratch folder row under the library row.
    pub scratch: LibraryRow,
    /// The autosave row under the scratch row.
    pub autosave: AutosaveRow,
    /// The rows that step through a choice, under the autosave row.
    pub cycles: Vec<CycleRow>,
    /// The note under them.
    pub note: (Point, String),
}

/// The Workflow tab state.
#[derive(Debug, Clone)]
pub struct WorkflowTab {
    prefs: WorkflowPrefs,
    hover: Option<Point>,
    /// How far the rows are scrolled up (only when they do not fit the panel).
    scroll: f64,
}

impl WorkflowTab {
    /// A tab editing `prefs`.
    pub fn new(prefs: WorkflowPrefs) -> Self {
        Self {
            prefs,
            hover: None,
            scroll: 0.0,
        }
    }

    /// The edited preferences.
    pub fn prefs(&self) -> &WorkflowPrefs {
        &self.prefs
    }

    /// Sets the library folder draft (`None`: the default folder).
    pub(crate) fn set_library_folder(&mut self, folder: Option<PathBuf>) {
        self.prefs.library_folder = folder;
    }

    /// Sets the scratch folder draft (`None`: the temporary folder).
    pub(crate) fn set_scratch_folder(&mut self, folder: Option<PathBuf>) {
        self.prefs.scratch_folder = folder;
    }

    fn get(&self, pref: Pref) -> bool {
        match pref {
            Pref::AutoRoute => self.prefs.auto_route,
            Pref::CreateKeepsBrowserOpen => self.prefs.create_keeps_browser_open,
            Pref::FollowSong => self.prefs.follow_song,
            Pref::FollowSelection => self.prefs.follow_selection,
            Pref::ShowTooltips => self.prefs.show_tooltips,
            Pref::OpenLastProject => self.prefs.open_last_project,
            Pref::ReturnToStart => self.prefs.return_to_start_on_stop,
            Pref::ShowStartScreen => self.prefs.show_start_screen,
        }
    }

    fn flip(&mut self, pref: Pref) {
        match pref {
            Pref::AutoRoute => self.prefs.auto_route = !self.prefs.auto_route,
            Pref::CreateKeepsBrowserOpen => {
                self.prefs.create_keeps_browser_open = !self.prefs.create_keeps_browser_open;
            }
            Pref::FollowSong => self.prefs.follow_song = !self.prefs.follow_song,
            Pref::FollowSelection => self.prefs.follow_selection = !self.prefs.follow_selection,
            Pref::ShowTooltips => self.prefs.show_tooltips = !self.prefs.show_tooltips,
            Pref::ReturnToStart => {
                self.prefs.return_to_start_on_stop = !self.prefs.return_to_start_on_stop;
            }
            Pref::OpenLastProject => {
                self.prefs.open_last_project = !self.prefs.open_last_project;
            }
            Pref::ShowStartScreen => {
                self.prefs.show_start_screen = !self.prefs.show_start_screen;
            }
        }
    }

    /// The area the rows show in: under the title, above the footer buttons.
    fn viewport(panel: Rect) -> Rect {
        Rect::new(
            panel.x0 + PAD,
            panel.y0 + TITLE,
            panel.x1 - PAD,
            (panel.y1 - FOOTER).max(panel.y0 + TITLE),
        )
    }

    /// The largest scroll: what the rows need beyond the viewport (zero when they fit).
    fn max_scroll(&self, panel: Rect) -> f64 {
        let l = self.layout_at(panel, 0.0);
        let content = l.note.0.y + 20.0 - (panel.y0 + TITLE);
        (content - Self::viewport(panel).height()).max(0.0)
    }

    /// Lays the tab out inside `panel`, shifted up by the scroll.
    pub fn layout(&self, panel: Rect) -> WorkflowLayout {
        let scroll = self.scroll.clamp(0.0, self.max_scroll(panel));
        self.layout_at(panel, scroll)
    }

    fn layout_at(&self, panel: Rect, scroll: f64) -> WorkflowLayout {
        let x0 = panel.x0 + PAD;
        let inner = panel.width() - 2.0 * PAD;
        let mut y = panel.y0 + TITLE - scroll;
        let mut toggles = Vec::new();
        for (pref, label, description) in [
            (
                Pref::AutoRoute,
                "Auto-route new devices",
                "A new instrument gets its mixer channel and song track, armed. Shift at create inverts it.",
            ),
            (
                Pref::CreateKeepsBrowserOpen,
                "Create keeps the browser open",
                "After creating a device from the browser, the browser stays open.",
            ),
            (
                Pref::FollowSong,
                "Follow song while playing",
                "The arrangement and piano roll scroll to keep the playhead visible while playing.",
            ),
            (
                Pref::FollowSelection,
                "Automation follows the selection",
                "Touching a control shows its lane in the arrangement (an empty lane is added; no data is written).",
            ),
            (
                Pref::ShowTooltips,
                "Show tooltips",
                "A button says what it does, with its shortcut, after the pointer rests on it.",
            ),
            (
                Pref::OpenLastProject,
                "Open last project at start-up",
                "Start with the song that was open last time (a project named on the command line wins).",
            ),
            (
                Pref::ReturnToStart,
                "Return to start on stop",
                "Stop goes back to where playback started; a second Stop goes to the start of the song.",
            ),
            (
                Pref::ShowStartScreen,
                "Show the start screen at start-up",
                "A new song, templates and recent songs when no song opens; File > Start Screen shows it any time.",
            ),
        ] {
            toggles.push(Toggle {
                rect: Rect::new(x0, y, x0 + inner, y + ROW),
                pref,
                label,
                description,
                on: self.get(pref),
            });
            y += ROW + GAP;
        }
        let folder_row = |y: f64, folder: &Option<PathBuf>, unset: &str| LibraryRow {
            rect: Rect::new(x0, y, x0 + inner, y + ROW),
            path: folder
                .as_ref()
                .map_or_else(|| unset.to_string(), |p| shorten(&p.to_string_lossy())),
            default: Rect::new(x0 + inner - BUTTON_W, y + 6.0, x0 + inner, y + 34.0),
            choose: Rect::new(
                x0 + inner - 2.0 * BUTTON_W - GAP,
                y + 6.0,
                x0 + inner - BUTTON_W - GAP,
                y + 34.0,
            ),
        };
        let library = folder_row(
            y,
            &self.prefs.library_folder,
            "the default folder (Documents/Atomik Rack/Library)",
        );
        y += ROW + GAP;
        let scratch = folder_row(
            y,
            &self.prefs.scratch_folder,
            "the temporary folder of the system",
        );
        y += ROW + GAP;
        let autosave = AutosaveRow {
            rect: Rect::new(x0, y, x0 + inner, y + ROW),
            value: match self.prefs.autosave_minutes {
                0 => "Off".to_string(),
                m => format!("{m} min"),
            },
            button: Rect::new(x0 + inner - BUTTON_W, y + 8.0, x0 + inner, y + 36.0),
        };
        y += ROW + GAP;
        let mut cycles = Vec::new();
        for (which, label, description, value) in [
            (
                Cycle::RecordMode,
                "Recording over clips",
                "Replace adds the take as a clip or take group; Layer merges it into the clip under it; Alt lanes gives each loop pass its own lane.",
                self.prefs.record_mode.label(),
            ),
            (
                Cycle::KeepEvents,
                "Notes outside a clip",
                "A note placed past its clip's end: Keep leaves it silent, Expand lengthens the clip, New clip moves it.",
                self.prefs.keep_events.label(),
            ),
            (
                Cycle::WarpImports,
                "Warp on import",
                "Audio with a tempo or a whole number of bars follows the song tempo; Loops only skips one-shots.",
                self.prefs.warp_imports.label(),
            ),
            (
                Cycle::MasterKeyboard,
                "Master keyboard",
                "Standard plays the selected track; Separated plays the track picked with the arrow of its header.",
                self.prefs.master_keyboard.label(),
            ),
            (
                Cycle::MiddleC,
                "Middle C (note 60) is",
                "The octave number every note name shows and reads: C4 is the common naming, C3 the other. Saved in workflow.json; songs are not changed.",
                match self.prefs.middle_c {
                    atomik_core::MiddleC::C4 => "C4",
                    atomik_core::MiddleC::C3 => "C3",
                },
            ),
            (
                Cycle::FocusFollows,
                "Focus follows the active song",
                "Which of the Play Focus (audio) and the Input Focus (MIDI keyboard) go to the song you work in.",
                self.prefs.focus_follows.label(),
            ),
            (
                Cycle::ImportPlacement,
                "Drop placement",
                "Where audio files dropped into the arrangement start: at the drop position, at the playhead, or at the start of the song.",
                self.prefs.import_placement.label(),
            ),
            (
                Cycle::ImportDestination,
                "Import destination",
                "Where File > Import Audio puts the files: on the selected audio track (its selected lane), on new tracks, or on the selected track when there is one and new tracks when there is not.",
                self.prefs.import_destination.label(),
            ),
            (
                Cycle::ImportPosition,
                "Import position",
                "Where File > Import Audio starts the files: at the playhead (snapped to the grid) or at the start of the song.",
                self.prefs.import_position.label(),
            ),
            (
                Cycle::ImportWarpMode,
                "Warp mode on import",
                "The stretch mode of an imported clip that is warped: Beats for drums and percussive loops, Tonal for sustained material, Repitch to change speed and pitch together.",
                self.prefs.import_warp_mode.label(),
            ),
            (
                Cycle::ImportDetectTempo,
                "Detect tempo on import",
                "On reads the tempo of an imported file from its metadata or from the length of its bars. Off leaves that out: only All files warps, at the song tempo.",
                if self.prefs.import_detect_tempo {
                    "On"
                } else {
                    "Off"
                },
            ),
        ] {
            let button = Rect::new(x0 + inner - 2.0 * BUTTON_W, y + 8.0, x0 + inner, y + 36.0);
            let text_width = (button.x0 - (x0 + 36.0) - 12.0).max(40.0);
            let lines = estimated_lines(description, text_width);
            let h = ROW + (lines - 1) as f64 * LINE;
            cycles.push(CycleRow {
                rect: Rect::new(x0, y, x0 + inner, y + h),
                which,
                label,
                description,
                lines,
                text_width,
                value: value.to_string(),
                button,
            });
            y += h + GAP;
        }
        WorkflowLayout {
            toggles,
            library,
            scratch,
            autosave,
            cycles,
            note: (
                Point::new(x0, y + 12.0),
                "Saved in workflow.json next to settings.json when you press Apply.".to_string(),
            ),
        }
    }

    /// Handles an event inside `panel`.
    pub(crate) fn handle(&mut self, event: &UiEvent, panel: Rect) -> TabOutcome {
        match event {
            UiEvent::Key {
                key, pressed: true, ..
            } => match key {
                Key::Escape => return TabOutcome::Cancel,
                Key::Enter => return TabOutcome::Apply,
                _ => {}
            },
            UiEvent::PointerMove { pos, .. } => self.hover = Some(*pos),
            UiEvent::PointerLeave => self.hover = None,
            UiEvent::Wheel { delta, .. } => {
                let max = self.max_scroll(panel);
                self.scroll = (self.scroll - delta.y * SCROLL_STEP).clamp(0.0, max);
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } if Self::viewport(panel).contains(*pos) => {
                let layout = self.layout(panel);
                if layout.library.choose.contains(*pos) {
                    return TabOutcome::PickLibraryFolder;
                }
                if layout.library.default.contains(*pos) {
                    self.prefs.library_folder = None;
                }
                if layout.scratch.choose.contains(*pos) {
                    return TabOutcome::PickScratchFolder;
                }
                if layout.scratch.default.contains(*pos) {
                    self.prefs.scratch_folder = None;
                }
                if layout.autosave.button.contains(*pos) {
                    self.prefs.autosave_minutes = next_autosave(self.prefs.autosave_minutes);
                }
                for row in &layout.cycles {
                    if row.button.contains(*pos) {
                        match row.which {
                            Cycle::RecordMode => {
                                self.prefs.record_mode = self.prefs.record_mode.next();
                            }
                            Cycle::KeepEvents => {
                                self.prefs.keep_events = self.prefs.keep_events.next();
                            }
                            Cycle::MasterKeyboard => {
                                self.prefs.master_keyboard = self.prefs.master_keyboard.next();
                            }
                            Cycle::MiddleC => {
                                self.prefs.middle_c = self.prefs.middle_c.next();
                            }
                            Cycle::FocusFollows => {
                                self.prefs.focus_follows = self.prefs.focus_follows.next();
                            }
                            Cycle::WarpImports => {
                                self.prefs.warp_imports = self.prefs.warp_imports.next();
                            }
                            Cycle::ImportPlacement => {
                                self.prefs.import_placement = self.prefs.import_placement.next();
                            }
                            Cycle::ImportDestination => {
                                self.prefs.import_destination =
                                    self.prefs.import_destination.next();
                            }
                            Cycle::ImportPosition => {
                                self.prefs.import_position = self.prefs.import_position.next();
                            }
                            Cycle::ImportWarpMode => {
                                let all = atomik_model::WarpMode::ALL;
                                let i = all
                                    .iter()
                                    .position(|m| *m == self.prefs.import_warp_mode)
                                    .unwrap_or(0);
                                self.prefs.import_warp_mode = all[(i + 1) % all.len()];
                            }
                            Cycle::ImportDetectTempo => {
                                self.prefs.import_detect_tempo = !self.prefs.import_detect_tempo;
                            }
                        }
                    }
                }
                let hit = layout.toggles.into_iter().find(|t| t.rect.contains(*pos));
                if let Some(t) = hit {
                    self.flip(t.pref);
                }
            }
            _ => {}
        }
        TabOutcome::Open
    }

    /// Paints the tab inside `panel`.
    pub fn paint(&self, canvas: &mut dyn Canvas, theme: &Theme, panel: Rect) {
        let l = self.layout(panel);
        canvas.push_clip(&Self::viewport(panel).into());
        for t in &l.toggles {
            if self.hover.is_some_and(|p| t.rect.contains(p)) {
                canvas.fill_with(RoundedRect::from_rect(t.rect, 6.0), theme.browser_row);
            }
            let boxr = Rect::new(
                t.rect.x0 + 8.0,
                t.rect.y0 + 6.0,
                t.rect.x0 + 24.0,
                t.rect.y0 + 22.0,
            );
            let shape = RoundedRect::from_rect(boxr, 3.0);
            if t.on {
                canvas.fill_with(shape, theme.focus);
            }
            canvas.stroke_with(shape, 1.2, theme.text_muted);
            canvas.text(&TextRun::new(
                t.label,
                Point::new(t.rect.x0 + 36.0, t.rect.y0 + 18.0),
                13.0,
                theme.text,
            ));
            canvas.text(&TextRun::new(
                t.description,
                Point::new(t.rect.x0 + 36.0, t.rect.y0 + 36.0),
                11.0,
                theme.text_muted,
            ));
        }
        for (lib, title) in [
            (&l.library, "Library folder"),
            (&l.scratch, "Scratch folder"),
        ] {
            canvas.text(&TextRun::new(
                title,
                Point::new(lib.rect.x0 + 36.0, lib.rect.y0 + 18.0),
                13.0,
                theme.text,
            ));
            canvas.text(&TextRun::new(
                lib.path.clone(),
                Point::new(lib.rect.x0 + 36.0, lib.rect.y0 + 36.0),
                11.0,
                theme.text_muted,
            ));
            for (r, label) in [(lib.choose, "Choose..."), (lib.default, "Default")] {
                let shape = RoundedRect::from_rect(r, 6.0);
                let lit = self.hover.is_some_and(|p| r.contains(p));
                canvas.fill_with(
                    shape,
                    if lit {
                        theme.selection
                    } else {
                        theme.browser_row
                    },
                );
                canvas.text(
                    &TextRun::new(
                        label,
                        Point::new(r.center().x, r.y0 + 15.5),
                        12.0,
                        theme.text,
                    )
                    .align(Align::Center),
                );
            }
        }
        let auto = &l.autosave;
        canvas.text(&TextRun::new(
            "Autosave",
            Point::new(auto.rect.x0 + 36.0, auto.rect.y0 + 18.0),
            13.0,
            theme.text,
        ));
        canvas.text(&TextRun::new(
            "A changed project is copied to the recovery folder this often; the next start offers it after a crash.",
            Point::new(auto.rect.x0 + 36.0, auto.rect.y0 + 36.0),
            11.0,
            theme.text_muted,
        ));
        {
            let r = auto.button;
            let lit = self.hover.is_some_and(|p| r.contains(p));
            canvas.fill_with(
                RoundedRect::from_rect(r, 6.0),
                if lit {
                    theme.selection
                } else {
                    theme.browser_row
                },
            );
            canvas.text(
                &TextRun::new(
                    auto.value.clone(),
                    Point::new(r.center().x, r.y0 + 16.5),
                    12.0,
                    theme.text,
                )
                .align(Align::Center),
            );
        }
        for row in &l.cycles {
            canvas.text(&TextRun::new(
                row.label,
                Point::new(row.rect.x0 + 36.0, row.rect.y0 + 18.0),
                13.0,
                theme.text,
            ));
            let lines = wrap_description(canvas, row.description, row.text_width, row.lines);
            for (i, line) in lines.into_iter().enumerate() {
                canvas.text(&TextRun::verbatim(
                    line,
                    Point::new(row.rect.x0 + 36.0, row.rect.y0 + 36.0 + i as f64 * LINE),
                    11.0,
                    theme.text_muted,
                ));
            }
            let r = row.button;
            let lit = self.hover.is_some_and(|p| r.contains(p));
            canvas.fill_with(
                RoundedRect::from_rect(r, 6.0),
                if lit {
                    theme.selection
                } else {
                    theme.browser_row
                },
            );
            canvas.text(
                &TextRun::new(
                    row.value.clone(),
                    Point::new(r.center().x, r.y0 + 16.5),
                    12.0,
                    theme.text,
                )
                .align(Align::Center),
            );
        }
        canvas.text(&TextRun::new(
            l.note.1.clone(),
            l.note.0,
            11.5,
            theme.text_muted,
        ));
        canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_c_row_steps_between_c4_and_c3() {
        let mut tab = WorkflowTab::new(WorkflowPrefs::default());
        let panel = Rect::new(0.0, 0.0, 900.0, 4_000.0);
        let click = |tab: &mut WorkflowTab| {
            let row = tab
                .layout(panel)
                .cycles
                .into_iter()
                .find(|r| r.which == Cycle::MiddleC)
                .expect("the row is there");
            let at = row.button.center();
            tab.handle(
                &UiEvent::PointerDown {
                    pos: at,
                    button: PointerButton::Primary,
                    modifiers: atomik_ui::Modifiers::NONE,
                    clicks: 1,
                },
                panel,
            );
            row.value
        };
        assert_eq!(click(&mut tab), "C4", "the row starts at the default");
        assert_eq!(tab.prefs().middle_c, atomik_core::MiddleC::C3);
        assert_eq!(click(&mut tab), "C3");
        assert_eq!(tab.prefs().middle_c, atomik_core::MiddleC::C4);
    }
}
