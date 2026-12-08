//! The Import Song from Another DAW dialog in the shell: the tracks of the song that was read,
//! the instrument each one gets, the song's tempo, meter and loop.
//!
//! It is a view of `atomik_ui` ([`atomik_ui::ProjectDialogView`]) that the core feeds once a
//! frame: the dialog shows while [`crate::AppCore::project_dialog`] says so and takes every event
//! while it does (it is modal).

use super::*;
use atomik_ui::ProjectDialogView;

impl<B: AudioBackend> Shell<B> {
    /// Whether the import dialog shows.
    pub fn project_dialog_visible(&self) -> bool {
        self.project_dialog.is_some()
    }

    /// The dialog, while it shows.
    pub fn project_dialog_view(&self) -> Option<&ProjectDialogView> {
        self.project_dialog.as_ref()
    }

    /// Hands the dialog the core's state; called once a frame.
    pub(super) fn sync_project_ui(&mut self) {
        let size = self.size();
        match self.core.project_dialog() {
            Some(state) => {
                match &mut self.project_dialog {
                    Some(view) => {
                        view.set_state(state);
                        view.set_size((size.width, size.height));
                    }
                    None => {
                        self.project_dialog =
                            Some(ProjectDialogView::new((size.width, size.height), state));
                    }
                }
                self.repaint = true;
            }
            None => {
                if self.project_dialog.take().is_some() {
                    self.repaint = true;
                }
            }
        }
    }

    /// An event for the dialog (it takes every one while it shows).
    pub(super) fn project_dialog_event(&mut self, event: &UiEvent) -> Option<Vec<ShellRequest>> {
        let view = self.project_dialog.as_mut()?;
        self.repaint = true;
        let actions = view.handle(event);
        for action in actions {
            if let UiAction::ProjectDialog(choice) = action {
                self.core.project_dialog_choice(choice);
            }
        }
        self.sync_project_ui();
        Some(Vec::new())
    }

    /// The tooltip of the dialog under `pos`.
    pub(super) fn project_help(&self, pos: Point) -> Option<atomik_ui::Help> {
        self.project_dialog.as_ref()?.help_at(pos)
    }

    /// Paints the dialog.
    pub(super) fn paint_project_dialog(
        &mut self,
        canvas: &mut dyn Canvas,
        theme: &atomik_ui::Theme,
    ) {
        if let Some(view) = &mut self.project_dialog {
            view.paint(canvas, theme);
        }
    }
}
