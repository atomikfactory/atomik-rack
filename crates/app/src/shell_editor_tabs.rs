//! The editor tabs in the shell: the row at the top of the lower pane that switches between
//! the editors ([`atomik_ui::EditorTabsView`]), the place it takes, and the way back to the
//! piano roll (Escape, `view.piano_roll`, and the cycle commands).
//!
//! * **Place.** While one of the tabbed editors fills the lower pane the row takes
//!   [`EDITOR_TABS_HEIGHT`] off the top of it, and the editor gets the rest: its bounds are
//!   [`Shell::editor_body`] (every pass that lays out or paints keeps them in step, so an editor
//!   that opened by any command or action finds its place).
//! * **Pointer.** The row takes the pointer inside its rectangle: a press on an enabled tab
//!   opens that editor, the editors below never see it.
//! * **Escape.** In every editor but the piano roll, Escape goes back to the piano roll when
//!   nothing of the editor's own uses it first (a text field, a drag, a selection the editor
//!   clears with Escape: the first Escape ends that, the next one goes back). The editors that
//!   close themselves on an idle Escape (the sample, step, slice, sequencer and container
//!   editors, the plugin parameters) are noticed by the pane that changed; the others ask the
//!   view ([`atomik_ui::TabEditorView::escape_pending`] and its siblings).

use super::*;
use atomik_ui::{EDITOR_TABS_HEIGHT, EditorTab};

impl<B: AudioBackend> Shell<B> {
    /// Whether `pane` is an editor that has a tab.
    pub(super) fn is_tabbed_pane(pane: Pane) -> bool {
        matches!(
            pane,
            Pane::PianoRoll
                | Pane::StepEditor
                | Pane::TabEditor
                | Pane::ChordSheet
                | Pane::ChordTrainer
                | Pane::SampleEditor
                | Pane::SliceEditor
                | Pane::AudioEditor
        )
    }

    /// The row of tabs, while a tabbed editor fills the lower pane of the main window.
    pub fn editor_tabs_rect(&self) -> Option<Rect> {
        let song = self.layout().song?;
        if !Self::is_tabbed_pane(self.lower_pane()) || song.height() <= EDITOR_TABS_HEIGHT {
            return None;
        }
        Some(Rect::new(
            song.x0,
            song.y0,
            song.x1,
            song.y0 + EDITOR_TABS_HEIGHT,
        ))
    }

    /// What the lower pane gives the editor `pane` shows: the song area, less the row of tabs.
    pub(super) fn editor_body(&self, pane: Pane) -> Option<Rect> {
        let song = self.layout().song?;
        if Self::is_tabbed_pane(pane) && self.editor_tabs_rect().is_some() {
            Some(Rect::new(
                song.x0,
                song.y0 + EDITOR_TABS_HEIGHT,
                song.x1,
                song.y1,
            ))
        } else {
            Some(song)
        }
    }

    /// Gives the editor that shows its rectangle (the song area less the row of tabs).
    pub(super) fn sync_editor_bounds(&mut self) {
        let pane = self.lower_pane();
        if !Self::is_tabbed_pane(pane) {
            return;
        }
        let Some(body) = self.editor_body(pane) else {
            return;
        };
        match pane {
            Pane::PianoRoll => self.core.piano_roll_mut().set_bounds(body),
            Pane::TabEditor => self.core.tab_editor_mut().set_bounds(body),
            Pane::ChordSheet => self.core.chord_sheet_mut().set_bounds(body),
            Pane::ChordTrainer => self.core.chord_trainer_mut().set_bounds(body),
            Pane::SampleEditor => self.core.sample_editor_mut().set_bounds(body),
            Pane::StepEditor => self.core.step_editor_mut().set_bounds(body),
            Pane::SliceEditor => self.core.slice_editor_mut().set_bounds(body),
            Pane::AudioEditor => self.core.audio_editor_mut().set_bounds(body),
            _ => {}
        }
    }

    /// Places the row and gives it the tabs the selection allows.
    pub(super) fn sync_editor_tabs(&mut self) {
        self.sync_editor_bounds();
        if let Some(rect) = self.editor_tabs_rect() {
            self.editor_tabs.set_bounds(rect);
            let items = self.core.editor_tab_items();
            self.editor_tabs.set_items(items);
        }
    }

    /// The tabs as the row shows them now (tests, tooltips).
    pub fn editor_tab_items(&self) -> Vec<atomik_ui::EditorTabItem> {
        self.core.editor_tab_items()
    }

    /// The tooltip of the tab at `pos`.
    pub(super) fn editor_tabs_help(&self, pos: Point) -> Option<atomik_ui::Help> {
        self.editor_tabs_rect().filter(|r| r.contains(pos))?;
        self.editor_tabs.help_at(pos)
    }

    /// A pointer event inside the row. Returns whether the row took it.
    pub(super) fn editor_tabs_event(&mut self, event: &UiEvent, pos: Point) -> bool {
        if !self.editor_tabs_rect().is_some_and(|r| r.contains(pos)) {
            self.editor_tabs.set_hover(None);
            return false;
        }
        self.sync_editor_tabs();
        self.leave_hover();
        self.repaint = true;
        self.editor_tabs.set_hover(Some(pos));
        if let UiEvent::PointerDown {
            button: PointerButton::Primary,
            ..
        } = event
        {
            self.focused = WindowKind::Main;
            if let Some(tab) = self.editor_tabs.press(pos) {
                self.open_editor_tab(tab);
            }
        }
        true
    }

    /// Opens the editor of `tab` on the current selection and gives it the keys. False when it
    /// cannot open (the row greys it).
    pub fn open_editor_tab(&mut self, tab: EditorTab) -> bool {
        if !self.core.open_editor_tab(tab) {
            return false;
        }
        self.show_open_editor();
        true
    }

    /// The editor that opened shows in the lower pane and has the keys.
    fn show_open_editor(&mut self) {
        self.reveal_lower_pane();
        self.layout_view();
        self.focus_editor();
        self.repaint = true;
    }

    /// `view.next_editor` / `view.previous_editor`.
    pub(super) fn cycle_editor(&mut self, forward: bool) {
        if self.core.cycle_editor_tab(forward).is_some() {
            self.show_open_editor();
        }
    }

    /// Back to the piano roll (Escape in another editor, `view.piano_roll`). False when there
    /// is no note clip to open it on: nothing changes then.
    pub(super) fn return_to_piano_roll(&mut self) -> bool {
        self.open_editor_tab(EditorTab::PianoRoll)
    }

    /// Whether the editor of `pane` still has something of its own for Escape (a drag, a
    /// selection, a drill that runs): it keeps the key then. Only the editors that do not close
    /// themselves on an idle Escape are asked.
    pub(super) fn escape_pending_in(&self, pane: Pane) -> bool {
        match pane {
            Pane::TabEditor => self.core.tab_editor().escape_pending(),
            Pane::ChordSheet => self.core.chord_sheet().escape_pending(),
            Pane::ChordTrainer => self.core.chord_trainer().escape_pending(),
            _ => false,
        }
    }

    /// Whether an Escape that reaches `pane` as a key may take the editor back to the piano
    /// roll: `pane` is an editor that is not the piano roll, it shows, and no text field has
    /// the keyboard.
    pub(super) fn escape_may_go_back(&self, pane: Pane) -> bool {
        let editor = matches!(
            pane,
            Pane::StepEditor
                | Pane::TabEditor
                | Pane::ChordSheet
                | Pane::ChordTrainer
                | Pane::SampleEditor
                | Pane::SliceEditor
                | Pane::SeqEditor
                | Pane::ContainerEditor
                | Pane::PluginParams
        );
        editor && self.lower_pane() == pane && !self.context_stack().is_text()
    }

    /// Escape was given to `pane` (`self.escape_may_go_back(pane)` held, `pending` is
    /// [`Self::escape_pending_in`] from before the key): when the editor closed itself, or
    /// does not close and had nothing to end, the piano roll opens.
    pub(super) fn after_escape(&mut self, pane: Pane, pending: bool) {
        let closed = self.lower_pane() != pane;
        let self_closing = !matches!(
            pane,
            Pane::TabEditor | Pane::ChordSheet | Pane::ChordTrainer
        );
        if (self_closing && closed) || (!self_closing && !pending) {
            self.return_to_piano_roll();
        }
    }
}
