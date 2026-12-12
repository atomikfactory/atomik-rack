//! The editor tabs in the app core: which editor of the lower pane shows, which others can open
//! for the current selection, and the switch between them.
//!
//! The shell draws the row of tabs ([`atomik_ui::EditorTabsView`]) and runs a click, the
//! `view.next_editor` / `view.previous_editor` / `view.piano_roll` commands and Escape through
//! [`AppCore::open_editor_tab`]. Opening an editor here closes every other one first, so one
//! editor shows at a time, and the note editors keep the clip they were on: the piano roll, the
//! tab editor and the step editor hand the same note clip to each other.

use super::drums::DRUM_MACHINE;
use super::slicer::LOOP_SLICER;
use super::*;
use atomik_ui::{EditorTab, EditorTabItem};

impl<S: EngineSink> AppCore<S> {
    /// The editor tab whose editor shows in the lower pane now, in the priority the lower pane
    /// uses; `None` when none of the tabs' editors shows (the arrangement, the console, or an
    /// editor that has no tab).
    pub fn current_editor_tab(&self) -> Option<EditorTab> {
        if self.sample_editor_device().is_some() {
            Some(EditorTab::Sample)
        } else if self.step_editor_device().is_some() {
            Some(EditorTab::Steps)
        } else if self.slice_editor_device().is_some() {
            Some(EditorTab::Slices)
        } else if self.seq_editor_device().is_some()
            || self.container_editor_device().is_some()
            || self.plugin_params_device().is_some()
        {
            None
        } else if self.chord_trainer_open() {
            Some(EditorTab::Trainer)
        } else if self.chord_sheet_open() {
            Some(EditorTab::Chords)
        } else if self.tab_editor_open() {
            Some(EditorTab::Tab)
        } else if self.piano_roll_open() {
            Some(EditorTab::PianoRoll)
        } else if self.audio_editor_clip().is_some() {
            Some(EditorTab::Audio)
        } else {
            None
        }
    }

    /// The first selected audio clip of the arrangement.
    fn selected_audio_clip(&self) -> Option<ClipId> {
        let song = &self.doc().song;
        self.arrangement
            .selected_clips()
            .into_iter()
            .find(|id| song.clip(*id).is_some_and(|(_, _, c)| c.content.is_audio()))
    }

    /// Whether the editor of `tab` can open for the current selection (the open one always can).
    pub fn editor_tab_enabled(&self, tab: EditorTab) -> bool {
        if self.current_editor_tab() == Some(tab) {
            return true;
        }
        match tab {
            EditorTab::PianoRoll | EditorTab::Tab => self.note_clip_to_keep().is_some(),
            EditorTab::Steps => self.doc().devices.iter().any(|d| d.type_id == DRUM_MACHINE),
            EditorTab::Chords | EditorTab::Trainer => true,
            EditorTab::Sample => self
                .flat_devices()
                .into_iter()
                .any(|(_, d)| self.registry.takes_samples(&d.type_id)),
            EditorTab::Slices => self
                .flat_devices()
                .into_iter()
                .any(|(_, d)| d.type_id == LOOP_SLICER),
            EditorTab::Audio => self.selected_audio_clip().is_some(),
        }
    }

    /// The tabs the row shows: every editor, the open one lit, the ones that cannot open greyed.
    pub fn editor_tab_items(&self) -> Vec<EditorTabItem> {
        let current = self.current_editor_tab();
        EditorTab::ALL
            .iter()
            .map(|&tab| EditorTabItem {
                tab,
                open: current == Some(tab),
                enabled: self.editor_tab_enabled(tab),
            })
            .collect()
    }

    /// The note clip a switch between note editors keeps: the one the piano roll or the tab
    /// editor is on, else the step editor's, else the default note clip of the selection.
    fn note_clip_to_keep(&self) -> Option<ClipId> {
        let song = &self.doc().song;
        let is_notes = |id: &ClipId| song.clip(*id).is_some_and(|(_, _, c)| c.content.is_notes());
        self.piano_clip
            .or(self.tab_clip)
            .or_else(|| self.step_editor.clip().filter(is_notes))
            .or_else(|| self.default_note_clip())
    }

    /// Closes every editor of the lower pane.
    fn close_all_editors(&mut self) {
        // One call closes one editor, in the order the lower pane shows them; the bound is only
        // a guard against an editor that would not close.
        for _ in 0..16 {
            if !self.close_open_editor() {
                break;
            }
        }
    }

    /// Opens the editor of `tab` (the others close). False, and nothing changes, when it cannot
    /// open for the current selection; true when it shows afterwards (also when it already did).
    pub fn open_editor_tab(&mut self, tab: EditorTab) -> bool {
        if self.current_editor_tab() == Some(tab) {
            return true;
        }
        if !self.editor_tab_enabled(tab) {
            return false;
        }
        let clip = self.note_clip_to_keep();
        self.close_all_editors();
        match tab {
            EditorTab::PianoRoll => match clip {
                Some(id) => self.open_piano_roll(id),
                None => return false,
            },
            EditorTab::Tab => match clip {
                Some(id) => self.open_tab_editor(id),
                None => return false,
            },
            EditorTab::Steps => {
                self.open_step_editor_default();
            }
            EditorTab::Chords => self.open_chord_sheet(),
            EditorTab::Trainer => self.open_chord_trainer(),
            EditorTab::Sample => {
                self.open_sample_editor_default();
            }
            EditorTab::Slices => {
                self.open_slice_editor_default();
            }
            EditorTab::Audio => {
                self.open_audio_editor_selected();
            }
        }
        self.current_editor_tab() == Some(tab)
    }

    /// Opens the next (`forward`) or previous editor tab that can open, wrapping round; with no
    /// tab's editor showing it starts from the first (or the last). The tab that opened, if any.
    pub fn cycle_editor_tab(&mut self, forward: bool) -> Option<EditorTab> {
        let all = EditorTab::ALL;
        let count = all.len();
        let current = self.current_editor_tab();
        let from = current.and_then(|c| all.iter().position(|&t| t == c));
        for step in 1..=count {
            let index = match (from, forward) {
                (Some(i), true) => (i + step) % count,
                (Some(i), false) => (i + count - step % count) % count,
                (None, true) => step - 1,
                (None, false) => count - step,
            };
            let tab = all[index];
            if Some(tab) != current && self.editor_tab_enabled(tab) && self.open_editor_tab(tab) {
                return Some(tab);
            }
        }
        None
    }
}
