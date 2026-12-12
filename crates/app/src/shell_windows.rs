//! The shell's windows: the rack and the console (mixer) can leave the main window for windows
//! of their own (View > Detach Rack / Detach Mixer).
//!
//! There is still one [`Shell`], one document and one view per pane; a window is a place where
//! panes are laid out. The shell owns each open window's size and scale ([`WinState`]) so it works
//! headless; the platform opens and closes the real windows to match [`Shell::windows_wanted`] and
//! reports their size and scale with [`Shell::handle_in`]. A detached pane fills its window below the
//! main menu bar, which the rack and console windows carry like the main window; the main window's
//! layout leaves the detached panes out ([`Shell::layout`]).
//!
//! The detached flags are saved in `ui-state.json` ([`UiState::windows`]) and restored at start.
//! Detaching does not change the F6 choice or the console's place in the lower pane: attaching
//! again (the command, or closing the window: [`Shell::window_closed`]) shows the pane in the
//! main window.

use super::*;
use crate::windows::{WindowGeom, WindowKind};

/// The main window's size until the platform reports the real one.
pub(super) const MAIN_SIZE: Size = Size::new(1280.0, 800.0);
/// The size a detached rack window opens with when no geometry was saved.
const RACK_SIZE: Size = Size::new(1280.0, 720.0);
/// The size a detached console window opens with when no geometry was saved.
const CONSOLE_SIZE: Size = Size::new(1280.0, 520.0);
/// The size a detached browser window opens with when no geometry was saved.
const BROWSER_SIZE: Size = Size::new(420.0, 720.0);
/// The size a detached Assistant window opens with when no geometry was saved.
const ASSISTANT_SIZE: Size = Size::new(420.0, 720.0);
/// The size the Spectrum EQ window opens with when no geometry was saved.
const SPECTRUM_EQ_SIZE: (f64, f64) = atomik_ui::spectrum_eq::DEFAULT_SIZE;
/// The size the Recording Meter window opens with when no geometry was saved.
const RECORDING_METER_SIZE: (f64, f64) = atomik_ui::recording_meter::DEFAULT_SIZE;
/// The size the Video window opens with when no geometry was saved.
const VIDEO_SIZE: (f64, f64) = atomik_ui::video_view::DEFAULT_SIZE;
/// The size the Fretboard window opens with when no geometry was saved.
const FRETBOARD_SIZE: (f64, f64) = atomik_ui::fretboard::DEFAULT_SIZE;

/// The size the Piano Keys window opens with when no geometry was saved.
const PIANO_KEYS_SIZE: Size = Size::new(900.0, atomik_ui::PIANO_KEYS_HEIGHT);

/// The longest time between two writes of the window geometry caused by moving or resizing.
const GEOM_SAVE_SECONDS: f64 = 2.0;

/// What the shell keeps per open window.
#[derive(Debug, Clone)]
pub(super) struct WinState {
    /// The inner size in logical units.
    pub(super) size: Size,
    /// The window's scale factor (windows on different monitors differ).
    pub(super) scale: f64,
    /// The pane the pointer is over in this window.
    pub(super) hover: Option<Pane>,
    /// The pane that had the keys the last time this window did.
    pub(super) last_focus: Pane,
    /// The window has changes to paint.
    pub(super) dirty: bool,
    /// The system says the window is minimized (the platform reports it, see
    /// [`Shell::set_window_minimized`]).
    pub(super) minimized: bool,
}

impl WinState {
    pub(super) fn new(size: Size, scale: f64, last_focus: Pane) -> Self {
        Self {
            size,
            scale,
            hover: None,
            last_focus,
            dirty: true,
            minimized: false,
        }
    }
}

/// The pane a detached window holds.
fn pane_of(kind: WindowKind) -> Pane {
    match kind {
        WindowKind::Console => Pane::Console,
        WindowKind::SpectrumEq => Pane::SpectrumEq,
        WindowKind::Browser => Pane::FileBrowser,
        WindowKind::PianoKeys => Pane::PianoKeys,
        WindowKind::Video => Pane::Video,
        WindowKind::RecordingMeter => Pane::RecordingMeter,
        WindowKind::Fretboard => Pane::Fretboard,
        WindowKind::BigMeter => Pane::BigMeter,
        WindowKind::Assistant => Pane::Assistant,
        WindowKind::Main | WindowKind::Rack => Pane::Rack,
    }
}

impl<B: AudioBackend> Shell<B> {
    fn win(&self, kind: WindowKind) -> Option<&WinState> {
        self.wins.get(&kind)
    }

    pub(super) fn win_mut(&mut self, kind: WindowKind) -> Option<&mut WinState> {
        self.wins.get_mut(&kind)
    }

    pub(super) fn hover_in(&self, window: WindowKind) -> Option<Pane> {
        self.win(window).and_then(|w| w.hover)
    }

    pub(super) fn set_hover_in(&mut self, window: WindowKind, hover: Option<Pane>) {
        if let Some(w) = self.win_mut(window) {
            w.hover = hover;
        }
    }

    /// The pointer left the pane it was over in the main window.
    pub(super) fn leave_hover(&mut self) {
        self.leave_hover_in(WindowKind::Main);
    }

    /// The pointer left the pane it was over in `window`: that pane gets a `PointerLeave`.
    pub(super) fn leave_hover_in(&mut self, window: WindowKind) {
        let hover = self.win_mut(window).and_then(|w| w.hover.take());
        if let Some(pane) = hover {
            self.forward(pane, &UiEvent::PointerLeave);
        }
    }

    pub(super) fn leave_all_hover(&mut self) {
        for window in self.wins.keys().copied().collect::<Vec<_>>() {
            self.leave_hover_in(window);
        }
    }

    /// The main window's logical size.
    pub(super) fn size(&self) -> Size {
        self.win(WindowKind::Main).map_or(MAIN_SIZE, |w| w.size)
    }

    /// The main window's scale factor.
    pub(super) fn scale(&self) -> f64 {
        self.win(WindowKind::Main).map_or(1.0, |w| w.scale)
    }

    /// The logical size of an open window (`None`: it is not open).
    pub fn window_size(&self, kind: WindowKind) -> Option<Size> {
        self.win(kind).map(|w| w.size)
    }

    /// The scale factor of an open window (`None`: it is not open).
    pub fn window_scale(&self, kind: WindowKind) -> Option<f64> {
        self.win(kind).map(|w| w.scale)
    }

    /// The physical size of an open window's content (`None`: it is not open).
    pub fn physical_size_in(&self, kind: WindowKind) -> Option<(u32, u32)> {
        self.win(kind).map(|w| {
            (
                (w.size.width * w.scale).ceil().max(1.0) as u32,
                (w.size.height * w.scale).ceil().max(1.0) as u32,
            )
        })
    }

    /// The windows that should be open: the main window, then each detached pane's. The platform
    /// opens and closes windows to match it after every call into the shell.
    pub fn windows_wanted(&self) -> Vec<WindowKind> {
        self.ui.windows.wanted()
    }

    /// Whether the pane of `kind` is in a window of its own.
    pub fn detached(&self, kind: WindowKind) -> bool {
        self.ui.windows.detached(kind)
    }

    pub(super) fn rack_detached(&self) -> bool {
        self.detached(WindowKind::Rack)
    }

    /// The platform tells whether the system has the window of `kind` minimized (a window with
    /// no area, or one the system reports as minimized). A minimized window shows nothing, so
    /// the analysis for the panels in it stops (see [`AppCore::set_analyse_only_shown`]).
    pub fn set_window_minimized(&mut self, kind: WindowKind, minimized: bool) {
        if let Some(w) = self.win_mut(kind) {
            w.minimized = minimized;
        }
    }

    /// Tells the core whether the rack is on screen right now: its window is not minimized and
    /// its pane is drawn (not behind the launcher, not left out of the main window). Only the
    /// windowed app, which asked the core to analyse what is shown, is told: any other host keeps
    /// the view as it was.
    pub(super) fn sync_rack_shown(&mut self) {
        if !self.core.analyse_only_shown() {
            return;
        }
        let minimized = |kind| self.win(kind).is_some_and(|w| w.minimized);
        let shown = if self.rack_detached() {
            !minimized(WindowKind::Rack)
        } else {
            self.rack_in_main() && !self.launcher_on_top() && !minimized(WindowKind::Main)
        };
        self.core.set_rack_window_shown(shown);
    }

    pub(super) fn console_detached(&self) -> bool {
        self.detached(WindowKind::Console)
    }

    pub(super) fn browser_detached(&self) -> bool {
        self.detached(WindowKind::Browser)
    }

    pub(super) fn assistant_detached(&self) -> bool {
        self.detached(WindowKind::Assistant)
    }

    /// The window that shows `pane`: its own while detached, else the main window.
    pub fn window_of(&self, pane: Pane) -> WindowKind {
        match pane {
            Pane::Rack if self.rack_detached() => WindowKind::Rack,
            Pane::Console if self.console_detached() => WindowKind::Console,
            Pane::SpectrumEq => WindowKind::SpectrumEq,
            Pane::PianoKeys => WindowKind::PianoKeys,
            Pane::Video => WindowKind::Video,
            Pane::RecordingMeter => WindowKind::RecordingMeter,
            Pane::Fretboard => WindowKind::Fretboard,
            Pane::BigMeter => WindowKind::BigMeter,
            Pane::FileBrowser if self.browser_detached() => WindowKind::Browser,
            Pane::Assistant if self.assistant_detached() => WindowKind::Assistant,
            _ => WindowKind::Main,
        }
    }

    /// Where `pane` is drawn: its window and its rectangle in that window's logical units (`None`
    /// while it is not shown). A detached pane fills its window.
    pub fn pane_rect(&self, pane: Pane) -> Option<(WindowKind, Rect)> {
        let window = self.window_of(pane);
        if window != WindowKind::Main {
            let size = self.window_size(window)?;
            // Below the menu bar, for the windows that carry one.
            let top = self.bar_height_in(window).min(size.height);
            return Some((window, Rect::new(0.0, top, size.width, size.height)));
        }
        let l = self.layout();
        let rect = match pane {
            Pane::Launcher if self.launcher_on_top() => Some(l.rack),
            Pane::Rack => (self.rack_in_main() && !self.launcher_on_top()).then_some(l.rack),
            Pane::Transport => Some(l.transport),
            Pane::FileBrowser => l.file_browser,
            Pane::TrackPanel => l.track_panel,
            Pane::History => l.history,
            Pane::Assistant => l.assistant,
            Pane::Console => (self.lower_pane() == Pane::Console)
                .then_some(l.song)
                .flatten(),
            song_pane => {
                if self.lower_pane() == song_pane {
                    self.editor_body(song_pane)
                } else {
                    None
                }
            }
        };
        rect.map(|r| (WindowKind::Main, r))
    }

    /// The rack shows in the main window.
    pub(super) fn rack_in_main(&self) -> bool {
        !self.rack_detached()
            && !self.maximised()
            && !(self.ui.show_song && !self.workflow.rack_visible)
    }

    /// The console shows in the main window's lower pane.
    pub(super) fn console_in_main(&self) -> bool {
        !self.console_detached() && self.ui.show_song && self.ui.show_console
    }

    /// The console shows somewhere: in its own window or in the lower pane. Its meters run then.
    pub(super) fn console_visible(&self) -> bool {
        self.console_detached() || self.console_in_main()
    }

    /// The lower pane is the console.
    pub(super) fn lower_is_console(&self) -> bool {
        self.ui.show_console && !self.console_detached()
    }

    /// Opens the state of the windows saved in `ui-state.json`: each detached pane gets its
    /// window state, sized from the saved geometry. Called once, before the first layout.
    pub(super) fn restore_windows(&mut self) {
        for kind in [
            WindowKind::Rack,
            WindowKind::Console,
            WindowKind::SpectrumEq,
            WindowKind::Browser,
            WindowKind::PianoKeys,
            WindowKind::Video,
            WindowKind::RecordingMeter,
            WindowKind::Fretboard,
            WindowKind::BigMeter,
            WindowKind::Assistant,
        ] {
            if self.detached(kind) {
                self.open_window(kind);
                if kind == WindowKind::Video {
                    self.core.set_video_shown(true);
                }
                if kind == WindowKind::Fretboard {
                    self.core.set_fretboard_window(true);
                }
                if kind == WindowKind::BigMeter {
                    // A detached meter is a shown one.
                    self.ui.big_meter_visible = true;
                    let view = self.core.view_mut();
                    view.set_big_meter_visible(true);
                    view.set_big_meter_detached(true);
                }
            }
        }
        self.apply_fretboard_ui();
        self.settle_detached_layout();
    }

    /// Hands the fretboard choices of `ui-state.json` to the views: the options of the neck and
    /// whether the strip shows under the tab staff (not while the window has it).
    pub(super) fn apply_fretboard_ui(&mut self) {
        self.core
            .set_fretboard_options(atomik_ui::FretboardOptions {
                left_handed: self.ui.fretboard_left_handed,
                labels: self.ui.fretboard_labels,
                chord_voicing: self.ui.fretboard_voicing,
            });
        let strip = self.ui.show_fretboard && !self.detached(WindowKind::Fretboard);
        self.core.set_fretboard_strip(strip);
        self.repaint = true;
    }

    /// The layout flags a detached pane needs: the song area shows while the rack is away (the
    /// main window would be empty), and a maximised console is the main window's own state.
    fn settle_detached_layout(&mut self) {
        if self.rack_detached() {
            self.ui.show_song = true;
        }
        if self.console_detached() {
            self.ui.console_maximised = false;
        }
    }

    /// The state of a window that opens now: the saved size or the default, the main scale.
    fn open_window(&mut self, kind: WindowKind) {
        let saved = self
            .ui
            .windows
            .geom(kind)
            .filter(|g| g.usable())
            .map(|g| Size::new(g.width, g.height));
        let size = saved.unwrap_or(match kind {
            WindowKind::BigMeter => crate::app_core::big_meter_window_size(),
            WindowKind::Console => CONSOLE_SIZE,
            WindowKind::SpectrumEq => Size::new(SPECTRUM_EQ_SIZE.0, SPECTRUM_EQ_SIZE.1),
            WindowKind::Browser => BROWSER_SIZE,
            WindowKind::PianoKeys => PIANO_KEYS_SIZE,
            WindowKind::Video => Size::new(VIDEO_SIZE.0, VIDEO_SIZE.1),
            WindowKind::RecordingMeter => Size::new(RECORDING_METER_SIZE.0, RECORDING_METER_SIZE.1),
            WindowKind::Fretboard => Size::new(FRETBOARD_SIZE.0, FRETBOARD_SIZE.1),
            WindowKind::Assistant => ASSISTANT_SIZE,
            WindowKind::Main | WindowKind::Rack => RACK_SIZE,
        });
        let scale = self.scale();
        self.wins
            .insert(kind, WinState::new(size, scale, pane_of(kind)));
        self.apply_scale(kind);
    }

    /// Tells the views in `kind`'s window the window's scale.
    pub(super) fn apply_scale(&mut self, kind: WindowKind) {
        let Some(scale) = self.window_scale(kind) else {
            return;
        };
        match kind {
            WindowKind::Rack => {
                self.core.handle_event(&UiEvent::ScaleChanged(scale));
            }
            WindowKind::Console => self.core.console_mut().set_scale(scale),
            WindowKind::SpectrumEq => self.core.spectrum_eq_mut().set_scale(scale),
            WindowKind::Browser => self.core.file_browser_mut().set_scale(scale),
            WindowKind::PianoKeys => self.core.piano_keys_mut().set_scale(scale),
            WindowKind::Video => self.core.video_window_mut().set_scale(scale),
            WindowKind::RecordingMeter => self.core.recording_meter_mut().set_scale(scale),
            WindowKind::Fretboard => self.core.fretboard_mut().set_scale(scale),
            // Painted by the shell at the window's scale.
            WindowKind::BigMeter => {}
            WindowKind::Assistant => self.core.assistant_view_mut().set_scale(scale),
            WindowKind::Main => {
                self.core.arrangement_mut().set_scale(scale);
                self.core.piano_roll_mut().set_scale(scale);
                self.core.tab_editor_mut().set_scale(scale);
                self.core.chord_sheet_mut().set_scale(scale);
                self.core.chord_trainer_mut().set_scale(scale);
                self.core.sample_editor_mut().set_scale(scale);
                self.core.step_editor_mut().set_scale(scale);
                self.core.slice_editor_mut().set_scale(scale);
                self.core.audio_editor_mut().set_scale(scale);
                self.core.seq_editor_mut().set_scale(scale);
                self.core.container_editor_mut().set_scale(scale);
                self.core.plugin_params_mut().set_scale(scale);
                self.banner.set_scale(scale);
                self.editor_tabs.set_scale(scale);
                if let Some(v) = &mut self.plugin_settings {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.relink {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.export {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.film {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.midi_maps {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.macros_panel {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.mod_matrix {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.param_search {
                    v.set_scale(scale);
                }
                if let Some((v, _)) = &mut self.palette {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.manual {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.quantize {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.scale {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.blind {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.silence {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.song_info {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.share {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.harmony_picker {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.reverb_send {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.kick_bass {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.zone {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.versions {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.backup {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.plugin_manager {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.masking {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.mixcheck {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.repetition {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.bass_read {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.delivery {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.sound_analyst {
                    v.set_scale(scale);
                }
                if let Some((v, _)) = &mut self.wavetable {
                    v.set_scale(scale);
                }
                if let Some((v, _)) = &mut self.color_picker {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.theme_editor {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.notes {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.chords {
                    v.set_scale(scale);
                }
                if let Some(v) = &mut self.warp {
                    v.set_scale(scale);
                }
                self.core.transport_bar_mut().set_scale(scale);
                if !self.browser_detached() {
                    self.core.file_browser_mut().set_scale(scale);
                }
                self.core.piano_keys_mut().set_scale(scale);
                self.core.track_panel_mut().set_scale(scale);
                self.core.history_mut().set_scale(scale);
                if !self.assistant_detached() {
                    self.core.assistant_view_mut().set_scale(scale);
                }
                // The panes that sit in the main window while attached.
                if !self.rack_detached() {
                    self.core.handle_event(&UiEvent::ScaleChanged(scale));
                }
                if !self.console_detached() {
                    self.core.console_mut().set_scale(scale);
                }
            }
        }
        self.repaint = true;
    }

    /// Detaches or attaches the pane of `kind` (the commands and [`Self::window_closed`]).
    pub(super) fn set_detached(&mut self, kind: WindowKind, detached: bool) {
        if kind == WindowKind::Main || self.detached(kind) == detached {
            return;
        }
        let pane = pane_of(kind);
        // A menu opened in the window that goes away, or over the pane that moves, is stale.
        self.context_menu = None;
        self.capture = None;
        self.window_bars.remove(&kind);
        self.leave_all_hover();
        self.ui.windows.set_detached(kind, detached);
        if kind == WindowKind::Browser {
            // The browser shows wherever it is: detaching keeps it visible, in its own window;
            // closing that window docks it again.
            self.ui.file_browser_visible = true;
            self.core.set_file_browser_visible(true);
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                self.apply_scale(WindowKind::Main);
            }
            self.set_focus(if detached { pane } else { self.live_pane(pane) });
            self.focused = self.window_of(self.focus);
            self.layout_view();
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::Assistant {
            // The pane shows wherever it is: detaching keeps it shown, in its own window;
            // closing that window docks it again.
            self.ui.assistant_visible = true;
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                self.apply_scale(WindowKind::Main);
            }
            self.set_focus(if detached { pane } else { self.live_pane(pane) });
            self.focused = self.window_of(self.focus);
            self.layout_view();
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::SpectrumEq {
            // A floating window with no place in the main layout: it opens and closes on its own.
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                if self.focus == pane {
                    let back = self.live_pane(Pane::Arrangement);
                    self.set_focus(back);
                }
            }
            self.layout_view();
            self.core.set_spectrum_eq_shown(detached);
            self.focused = self.window_of(self.focus);
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::Fretboard {
            // The neck leaves the strip under the tab staff for a window of its own; closing the
            // window (or attaching) puts the strip back. A window with no place in the main
            // layout, so the layout does not change.
            if detached {
                self.ui.show_fretboard = true;
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                if self.focus == pane {
                    let back = self.live_pane(Pane::Arrangement);
                    self.set_focus(back);
                }
            }
            self.core.set_fretboard_window(detached);
            self.apply_fretboard_ui();
            self.layout_view();
            if detached {
                self.set_focus(pane);
            }
            self.focused = self.window_of(self.focus);
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::BigMeter {
            // The meter leaves the rack for a window of its own (shown if it was hidden); docking
            // puts the overlay back. A window with no place in the main layout.
            let view = self.core.view_mut();
            if detached {
                view.set_big_meter_visible(true);
                view.set_big_meter_detached(true);
                self.ui.big_meter_visible = true;
                self.open_window(kind);
            } else {
                view.set_big_meter_detached(false);
                self.wins.remove(&kind);
                if self.focus == pane {
                    self.set_focus(self.live_pane(pane));
                }
            }
            self.layout_view();
            self.focused = self.window_of(self.focus);
            self.ui_changed();
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::RecordingMeter {
            // A floating window with no place in the main layout: it opens and closes on its own.
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                if self.focus == pane {
                    let back = self.live_pane(Pane::Arrangement);
                    self.set_focus(back);
                }
            }
            self.layout_view();
            self.focused = self.window_of(self.focus);
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::Video {
            // A floating window with no place in the main layout: it opens and closes on its own.
            // Open, it decodes the picture of the film; closed, nothing is held.
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                if self.focus == pane {
                    let back = self.live_pane(Pane::Arrangement);
                    self.set_focus(back);
                }
            }
            self.layout_view();
            self.core.set_video_shown(detached);
            self.focused = self.window_of(self.focus);
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if kind == WindowKind::PianoKeys {
            // A floating window with no place in the main layout, like the Spectrum EQ: opening
            // it gives it the keys, closing it lets go of the notes it was sounding.
            if detached {
                self.open_window(kind);
            } else {
                self.wins.remove(&kind);
                let released = self.core.piano_keys_mut().release_all();
                for action in released {
                    self.core.handle_action(action);
                }
                if self.focus == pane {
                    let back = self.live_pane(Pane::Arrangement);
                    self.set_focus(back);
                }
            }
            self.layout_view();
            if detached {
                self.set_focus(pane);
            }
            self.focused = self.window_of(self.focus);
            self.write_ui_state();
            self.repaint = true;
            return;
        }
        if detached {
            self.settle_detached_layout();
            self.open_window(kind);
        } else {
            self.wins.remove(&kind);
            match kind {
                WindowKind::Rack => self.workflow.rack_visible = true,
                WindowKind::Console => {
                    self.ui.show_song = true;
                    self.ui.show_console = true;
                }
                WindowKind::Main
                | WindowKind::SpectrumEq
                | WindowKind::Video
                | WindowKind::RecordingMeter
                | WindowKind::Fretboard
                | WindowKind::BigMeter
                | WindowKind::PianoKeys
                | WindowKind::Assistant
                | WindowKind::Browser => {}
            }
            self.seq_only_prev = None;
            self.apply_scale(WindowKind::Main);
            self.save_workflow();
        }
        if self.focus == pane {
            self.set_focus(pane);
        } else {
            self.set_focus(self.live_pane(self.focus));
        }
        self.focused = self.window_of(self.focus);
        self.layout_view();
        self.write_ui_state();
    }

    /// The OS closed the window of `kind`: its pane is attached to the main window again.
    /// Closing the main window is the platform's quit; nothing happens here.
    pub fn window_closed(&mut self, kind: WindowKind) {
        self.set_detached(kind, false);
        if kind == WindowKind::BigMeter {
            // Closing the Big Meter window switches the meter off, like its close button.
            self.core.view_mut().set_big_meter_visible(false);
            self.ui.big_meter_visible = false;
            self.ui_changed();
        }
    }

    // ------------------------------------------------------------------ focus

    /// Remembers that `pane` had the keys, for the window it is in.
    pub(super) fn remember_focus(&mut self, pane: Pane) {
        let window = self.window_of(pane);
        if let Some(w) = self.win_mut(window) {
            w.last_focus = pane;
        }
    }

    /// The window the open context menu belongs to (`None`: no menu is open).
    pub fn context_menu_window(&self) -> Option<WindowKind> {
        self.context_menu.as_ref().map(|o| o.window)
    }

    /// Looks at the templates folder again (the menu opens, a window gets the focus) and repaints
    /// when the list changed. The folder is not watched and never read on a timer.
    pub(super) fn refresh_templates_list(&mut self) {
        if self.core.reload_templates() {
            self.repaint = true;
        }
    }

    /// The window that has the OS focus as far as the shell knows.
    pub fn focused_window(&self) -> WindowKind {
        self.focused
    }

    /// The OS gave the keyboard focus to `kind`'s window: the keys go to the pane that last had
    /// them there (the rack in the rack window, the console in the console window), and the
    /// keymap context follows. Global shortcuts work from every window.
    pub fn window_focused(&mut self, kind: WindowKind) {
        // A window coming to the front shows the keys as `keymap.json` has them now, and the
        // templates the folder holds now (a file put there while the app was in the background).
        self.reload_keymap_file();
        self.refresh_templates_list();
        // A menu open in another window closes: one menu is open at a time.
        self.close_other_bars(kind);
        let Some(last) = self.win(kind).map(|w| w.last_focus) else {
            return;
        };
        self.focused = kind;
        let live = self.live_pane(last);
        let pane = if self.window_of(live) == kind {
            live
        } else {
            match kind {
                WindowKind::Main => self.live_pane(Pane::Arrangement),
                WindowKind::Rack => Pane::Rack,
                WindowKind::Console => Pane::Console,
                WindowKind::SpectrumEq => Pane::SpectrumEq,
                WindowKind::Browser => Pane::FileBrowser,
                WindowKind::PianoKeys => Pane::PianoKeys,
                WindowKind::Video => Pane::Video,
                WindowKind::RecordingMeter => Pane::RecordingMeter,
                WindowKind::Fretboard => Pane::Fretboard,
                WindowKind::BigMeter => Pane::BigMeter,
                WindowKind::Assistant => Pane::Assistant,
            }
        };
        self.set_focus(pane);
        self.repaint = true;
    }

    /// Some modal panel or the Settings dialog is open (they live in the main window).
    pub(super) fn modal_open(&self) -> bool {
        self.dialog.is_some()
            || self.about.is_some()
            || self.consent.is_some()
            || self.send_log_view.is_some()
            || self.start_screen.is_some()
            || self.controller_wizard.is_some()
            || self.audio_setup.is_some()
            || self.plugin_settings.is_some()
            || self.relink.is_some()
            || self.export.is_some()
            || self.film.is_some()
            || self.midi_maps.is_some()
            || self.macros_panel.is_some()
            || self.mod_matrix.is_some()
            || self.param_search.is_some()
            || self.palette.is_some()
            || self.manual.is_some()
            || self.quantize.is_some()
            || self.scale.is_some()
            || self.blind.is_some()
            || self.silence.is_some()
            || self.song_info.is_some()
            || self.share.is_some()
            || self.harmony_picker.is_some()
            || self.reverb_send.is_some()
            || self.kick_bass.is_some()
            || self.zone.is_some()
            || self.versions.is_some()
            || self.backup.is_some()
            || self.plugin_manager.is_some()
            || self.masking.is_some()
            || self.mixcheck.is_some()
            || self.repetition.is_some()
            || self.bass_read.is_some()
            || self.delivery.is_some()
            || self.sound_analyst.is_some()
            || self.wavetable.is_some()
            || self.color_picker.is_some()
            || self.theme_editor.is_some()
            || self.notes.is_some()
            || self.chords.is_some()
            || self.warp.is_some()
    }

    /// What follows every call that can change the shell: a modal that opened brings the main
    /// window forward (when other windows exist), and the repaint flag is handed to the windows.
    pub(super) fn after_event(&mut self, modal_before: bool, requests: &mut Vec<ShellRequest>) {
        let raise = ShellRequest::FocusWindow(WindowKind::Main);
        if !modal_before && self.modal_open() && self.wins.len() > 1 && !requests.contains(&raise) {
            requests.push(raise);
        }
        // An editor that this event opened takes its place below the row of editor tabs now.
        self.sync_editor_bounds();
        self.fold_repaint();
    }

    /// Marks every open window as needing a paint when `repaint` was raised.
    pub(super) fn fold_repaint(&mut self) {
        if self.repaint {
            self.repaint = false;
            for w in self.wins.values_mut() {
                w.dirty = true;
            }
        }
    }

    /// The frame of `window` was painted but not presented (the surface timed out or was
    /// hidden): paint it again at the next tick.
    pub fn repaint_window(&mut self, window: WindowKind) {
        if let Some(w) = self.win_mut(window) {
            w.dirty = true;
        }
    }

    /// `window` was painted.
    pub(super) fn mark_painted(&mut self, window: WindowKind) {
        if let Some(w) = self.win_mut(window) {
            w.dirty = false;
        }
    }

    // ------------------------------------------------------------------ menu bars

    /// The height of the menu bar at the top of `window`: the main window and the detached rack
    /// and console carry the one menu bar when the app draws it (not with a native menu bar);
    /// the small tool windows and the file browser have none.
    pub(super) fn bar_height_in(&self, window: WindowKind) -> f64 {
        let carries = matches!(
            window,
            WindowKind::Main | WindowKind::Rack | WindowKind::Console
        );
        if carries && self.menubar.is_some() {
            MENU_BAR_HEIGHT
        } else {
            0.0
        }
    }

    /// The width the menu bar needs: a window that carries it is never narrower. Zero when the
    /// window has no bar.
    pub fn menu_bar_width(&self, window: WindowKind) -> f64 {
        if self.bar_height_in(window) == 0.0 {
            return 0.0;
        }
        MenuBar::title_rects(&self.menu_model())
            .last()
            .map_or(0.0, |r| r.x1 + 4.0)
    }

    /// The bar state of `window` (`None`: it has no bar, or no bar state yet).
    pub(super) fn bar_ref(&self, window: WindowKind) -> Option<&MenuBar> {
        match window {
            WindowKind::Main => self.menubar.as_ref(),
            _ => self.window_bars.get(&window),
        }
    }

    /// The bar state of `window`, made when a window that carries a bar first needs it.
    pub(super) fn bar_mut(&mut self, window: WindowKind) -> Option<&mut MenuBar> {
        if self.bar_height_in(window) == 0.0 {
            return None;
        }
        match window {
            WindowKind::Main => self.menubar.as_mut(),
            _ => Some(self.window_bars.entry(window).or_default()),
        }
    }

    /// The windows that have a bar state.
    pub(super) fn bar_windows(&self) -> Vec<WindowKind> {
        self.bar_window_iter().collect()
    }

    /// [`Self::bar_windows`] without the list (the per-frame questions use it).
    fn bar_window_iter(&self) -> impl Iterator<Item = WindowKind> + '_ {
        self.menubar
            .as_ref()
            .map(|_| WindowKind::Main)
            .into_iter()
            .chain(self.window_bars.keys().copied())
    }

    /// The window whose menu is open, if any.
    pub fn open_menu_window(&self) -> Option<WindowKind> {
        self.bar_window_iter()
            .find(|&w| self.bar_ref(w).is_some_and(MenuBar::is_open))
    }

    /// A menu of the menu bar is open in some window.
    pub(super) fn any_bar_open(&self) -> bool {
        self.open_menu_window().is_some()
    }

    /// Closes the open menu in every window.
    pub(super) fn close_menubars(&mut self) {
        let was = self.any_bar_open();
        if let Some(bar) = self.menubar.as_mut() {
            bar.close();
        }
        for bar in self.window_bars.values_mut() {
            bar.close();
        }
        if was {
            for w in self.wins.values_mut() {
                w.dirty = true;
            }
        }
    }

    /// Closes the open menu of every window but `keep`: opening a menu closes the others.
    pub(super) fn close_other_bars(&mut self, keep: WindowKind) {
        let mut closed = Vec::new();
        for window in self.bar_windows() {
            if window != keep
                && let Some(bar) = self.bar_mut(window)
                && bar.is_open()
            {
                bar.close();
                closed.push(window);
            }
        }
        for window in closed {
            if let Some(w) = self.win_mut(window) {
                w.dirty = true;
            }
        }
    }

    /// An event for the menu bar of `window` (or, for a key, of the window whose menu is open).
    /// `None`: the bar leaves the event alone and it goes on to the panes.
    pub(super) fn menu_bar_event(
        &mut self,
        window: WindowKind,
        event: &UiEvent,
    ) -> Option<Vec<ShellRequest>> {
        let owner = self.open_menu_window();
        // A key goes to the open menu wherever it is; a press in another window closes it.
        let target = match (event, owner) {
            (UiEvent::Key { .. }, Some(o)) => o,
            _ => window,
        };
        if matches!(event, UiEvent::PointerDown { .. }) && owner.is_some_and(|o| o != window) {
            self.close_other_bars(window);
        }
        if self.bar_height_in(target) == 0.0 {
            return None;
        }
        // A press on the bar of a detached window gives its pane the keys, so the commands of
        // the menu (Select All, Copy) act on that window's pane.
        if target != WindowKind::Main
            && let UiEvent::PointerDown { pos, .. } = event
            && pos.y < MENU_BAR_HEIGHT
        {
            self.focused = target;
            self.set_focus(pane_of(target));
        }
        let model = self.menu_model();
        let size = self.window_size(target).unwrap_or_else(|| self.size());
        let bar = self.bar_mut(target)?;
        bar.set_window(size);
        let before = (bar.look(), bar.deep_look());
        let was_open = bar.is_open();
        let outcome = bar.handle(event, &model);
        let opened = !was_open && bar.is_open();
        let changed = (bar.look(), bar.deep_look()) != before;
        if opened {
            self.close_other_bars(target);
            // A menu that opens shows the keys as the file has them now, and the templates the
            // folder holds now (it is not watched).
            self.reload_keymap_file();
            self.refresh_templates_list();
        }
        match outcome {
            MenuBarOutcome::Ignored => None,
            MenuBarOutcome::Consumed => {
                // A move that leaves the bar as it was (the pointer inside one title) shows
                // nothing new, and one that changes it only repaints the window with the bar.
                let moved = matches!(event, UiEvent::PointerMove { .. });
                if !moved {
                    self.repaint = true;
                } else if changed && let Some(w) = self.win_mut(target) {
                    w.dirty = true;
                }
                self.leave_hover_in(target);
                Some(Vec::new())
            }
            MenuBarOutcome::Command(command) => {
                self.repaint = true;
                Some(self.execute_command(command))
            }
            // A dimmed Combine or Uncombine says why in the status line, as its key does.
            MenuBarOutcome::Refused(command @ (AppCommand::Combine | AppCommand::Uncombine)) => {
                self.repaint = true;
                Some(self.execute_command(command))
            }
            MenuBarOutcome::Refused(_) => {
                self.repaint = true;
                self.leave_hover_in(target);
                Some(Vec::new())
            }
        }
    }

    // ------------------------------------------------------------------ pointer

    /// A pointer event (or another event with no position) in a detached window: its pane takes
    /// everything but the menu bar (see [`Self::menu_bar_event`]); there is no banner or divider.
    pub(super) fn pointer_in_detached(
        &mut self,
        window: WindowKind,
        event: &UiEvent,
    ) -> Vec<ShellRequest> {
        let pane = pane_of(window);
        if matches!(event, UiEvent::PointerLeave) {
            self.leave_hover_in(window);
            return Vec::new();
        }
        let Some(pos) = super::pointer_pos(event) else {
            self.forward(pane, event);
            return Vec::new();
        };
        match self.hit_in(window, pos) {
            Some(Ok(hit)) => {
                if self.hover_in(window) != Some(hit) {
                    self.leave_hover_in(window);
                    self.set_hover_in(window, Some(hit));
                }
                if matches!(event, UiEvent::PointerDown { .. }) {
                    self.focused = window;
                    self.set_focus(hit);
                    self.capture = Some((window, Capture::Pane(hit)));
                }
                self.forward(hit, event);
            }
            _ => self.leave_hover_in(window),
        }
        Vec::new()
    }

    /// A drag that can end in another window is in progress (files from the file browser or the
    /// library). While it is, the platform resolves the window under the pointer and calls
    /// [`Self::handle_routed`].
    pub fn cross_window_drag(&self) -> bool {
        self.capture.is_some_and(|(_, c)| c == Capture::FileDrag)
            && self.file_drag.as_ref().is_some_and(|d| !d.cancelled)
    }

    // ------------------------------------------------------------------ drags between songs

    /// The pane whose drag of the selection (clips, a track, devices) is in progress: a release
    /// over a window of another song turns it into a copy there. While it is, the platform looks
    /// for the other songs' windows under the pointer and calls [`Self::take_song_drag`].
    pub fn song_drag(&self) -> Option<Pane> {
        match self.capture {
            Some((_, Capture::Pane(Pane::Arrangement)))
                if self.core.arrangement().carries_selection() =>
            {
                Some(Pane::Arrangement)
            }
            Some((_, Capture::Pane(Pane::Rack))) if self.core.view().carries_devices() => {
                Some(Pane::Rack)
            }
            _ => None,
        }
    }

    /// Ends the drag of [`Self::song_drag`] without moving anything and returns what it carried
    /// (the snapshot Copy would take). `None`, and the drag goes on, when nothing is carried.
    pub fn take_song_drag(&mut self) -> Option<crate::clipboard::ClipboardData> {
        let pane = self.song_drag()?;
        let data = self.core.carried_data(pane)?;
        self.core.end_carried_drag(pane);
        self.capture = None;
        self.capture_over = None;
        self.repaint = true;
        Some(data)
    }

    /// Pastes what a drag in another song carried at `pos` of `window` (logical units): clips
    /// on the lane and tick under the pointer, devices at the rack slot there, tracks after the
    /// track there. One undo step; a refusal is shown here.
    pub fn drop_song_data(
        &mut self,
        window: WindowKind,
        pos: Point,
        data: crate::clipboard::ClipboardData,
    ) {
        self.repaint = true;
        self.song_drag_left();
        let Some((pane, at)) = self.song_drop_spot(window, pos) else {
            return self.notify("Drop on the arrangement or the rack");
        };
        if let Err(message) = self.core.drop_carried(pane, at, data)
            && !message.is_empty()
        {
            self.notify(message);
        }
    }

    /// The pane a drag from another song lands in at `pos` of `window` and the point in that
    /// pane's own coordinates (the arrangement takes the window's, the rack its view's); the
    /// editors that sit where the arrangement is count as the arrangement. `None` over anything
    /// else.
    fn song_drop_spot(&self, window: WindowKind, pos: Point) -> Option<(Pane, Point)> {
        let pane = match self.hit_in(window, pos) {
            Some(Ok(pane @ Pane::Rack)) => pane,
            Some(Ok(
                Pane::Arrangement
                | Pane::PianoRoll
                | Pane::TabEditor
                | Pane::ChordSheet
                | Pane::ChordTrainer,
            )) => Pane::Arrangement,
            _ => return None,
        };
        let at = match pane {
            Pane::Rack => {
                let origin = self
                    .pane_rect(Pane::Rack)
                    .map_or(Point::ORIGIN, |(_, r)| r.origin());
                Point::new(pos.x - origin.x, pos.y - origin.y)
            }
            _ => pos,
        };
        Some((pane, at))
    }

    /// What the drag of the selection in this song carries, for the markers of the song it is
    /// over ([`Self::song_drag_over`]): `None` when no such drag is in progress.
    pub fn song_drag_carries(&self) -> Option<Carried> {
        let pane = self.song_drag()?;
        Some(match self.core.carried_data(pane)? {
            crate::clipboard::ClipboardData::Clips(clips) => Carried::Clips {
                notes: clips.entries.iter().all(|e| e.lane.is_notes()),
                audio: clips.entries.iter().all(|e| e.lane.is_audio()),
            },
            crate::clipboard::ClipboardData::Devices(_) => Carried::Devices,
            _ => Carried::Tracks,
        })
    }

    /// Something another song is dragging (`carried`) is over `pos` of `window` here, and has
    /// not been let go: the pane under it draws the marker it draws for files, at the place the
    /// drop would use: the lane and snapped tick for clips, the drop line at the rack slot for
    /// devices. Tracks, and anything over a pane that takes nothing of the kind, show none.
    pub fn song_drag_over(&mut self, window: WindowKind, pos: Point, carried: Carried) {
        let spot = self.song_drop_spot(window, pos);
        let rack = spot
            .filter(|(pane, _)| *pane == Pane::Rack && carried == Carried::Devices)
            .map(|(_, at)| at);
        let lanes = spot
            .filter(|(pane, _)| *pane == Pane::Arrangement)
            .map(|(_, at)| at);
        let (notes, audio) = match carried {
            Carried::Clips { notes, audio } => (notes, audio),
            _ => (false, false),
        };
        let clips = lanes.filter(|_| matches!(carried, Carried::Clips { .. }));
        self.core.view_mut().carried_devices_hover(rack);
        self.core
            .arrangement_mut()
            .carried_clips_hover(clips, notes, audio);
        self.repaint = true;
    }

    /// What another song was dragging over this one has left, was dropped or was cancelled:
    /// the markers go.
    pub fn song_drag_left(&mut self) {
        self.core.view_mut().carried_devices_hover(None);
        self.core
            .arrangement_mut()
            .carried_clips_hover(None, false, false);
        self.repaint = true;
    }

    /// The files of the drag out of the file browser that is in progress (not cancelled).
    pub fn file_drag_paths(&self) -> Option<Vec<PathBuf>> {
        self.file_drag
            .as_ref()
            .filter(|d| !d.cancelled)
            .map(|d| d.paths.clone())
    }

    /// Files dragged out of another song's file browser are over `pos` of `window` here
    /// (`release`: they were dropped): the same hover and drop as a drag in this song.
    pub fn foreign_file_drag(
        &mut self,
        window: WindowKind,
        pos: Point,
        paths: Vec<PathBuf>,
        release: bool,
    ) {
        self.repaint = true;
        if !release {
            return self.file_event(window, &UiEvent::FileHover { pos, paths });
        }
        if self.file_target_in(window, pos).is_some() {
            self.file_event(window, &UiEvent::FileDrop { pos, paths });
        } else {
            self.file_event(window, &UiEvent::FileHoverCancel);
        }
    }

    /// The files of another song's drag left this song's windows: the hover ends.
    pub fn foreign_file_drag_left(&mut self) {
        self.repaint = true;
        self.file_event(WindowKind::Main, &UiEvent::FileHoverCancel);
    }

    // ------------------------------------------------------------------ geometry

    /// Where the window of `kind` was last, as saved in `ui-state.json` (kept after the window
    /// closes, so the next detach opens it there). The platform places a window with it
    /// ([`crate::windows::place`]).
    pub fn saved_geom(&self, kind: WindowKind) -> Option<WindowGeom> {
        self.ui.windows.geom(kind).cloned()
    }

    /// The platform moved, resized, maximised or restored a window. Kept in memory; written to
    /// `ui-state.json` when a pane is detached or attached, on [`Self::shutdown`] and, from
    /// [`Self::frame_at`], at most every two seconds. A maximised window keeps its restored
    /// bounds: only the flag changes.
    pub fn window_moved(&mut self, kind: WindowKind, geom: WindowGeom) {
        if !self.wins.contains_key(&kind) {
            return;
        }
        let geom = match self.ui.windows.geom(kind) {
            Some(old) if geom.maximised => WindowGeom {
                maximised: true,
                monitor: geom.monitor.or_else(|| old.monitor.clone()),
                ..old.clone()
            },
            _ => geom,
        };
        if self.ui.windows.geom(kind) != Some(&geom) {
            self.ui.windows.set_geom(kind, geom);
            self.geom_dirty = true;
        }
    }

    /// Writes the window geometry if it changed and the last write is two seconds old.
    pub(super) fn flush_geometry(&mut self, now_seconds: f64) {
        if self.geom_dirty && now_seconds - self.geom_saved_at >= GEOM_SAVE_SECONDS {
            self.geom_dirty = false;
            self.geom_saved_at = now_seconds;
            self.write_ui_state();
        }
    }

    // ------------------------------------------------------------------ painting

    /// The title of `window`'s OS window: the main window's is [`Self::title`]; a detached pane
    /// names itself first (see [`WindowKind::title`], which serves every window of an event
    /// from one call of [`Self::title`]).
    pub fn title_in(&self, window: WindowKind) -> String {
        window.title(self.core.title())
    }

    /// A detached pane in its window: the pane from the top left corner, then the overlays.
    pub(super) fn paint_detached(&mut self, window: WindowKind, canvas: &mut dyn Canvas) {
        let Some((size, scale)) = self.win(window).map(|w| (w.size, w.scale)) else {
            return;
        };
        if window == WindowKind::PianoKeys {
            self.refresh_key_labels();
        }
        let top = self.bar_height_in(window);
        if window == WindowKind::Rack && top > 0.0 {
            // The rack view works in its own coordinates: its origin is below the menu bar.
            let clip = Rect::new(0.0, top * scale, size.width * scale, size.height * scale);
            canvas.push_clip(&clip.into());
            canvas.push_transform(Affine::translate((0.0, top * scale)));
            self.core.paint_pane(Pane::Rack, canvas);
            canvas.pop_transform();
            canvas.pop_clip();
        } else if window == WindowKind::BigMeter {
            // The meter at its own size on the window background, at the window's scale.
            let theme = self.core.view().theme().clone();
            canvas.push_transform(Affine::scale(scale));
            canvas.fill_with(
                Rect::new(0.0, 0.0, size.width, size.height),
                theme.background,
            );
            let margin = crate::app_core::BIG_METER_MARGIN;
            self.core
                .view()
                .paint_big_meter_at(canvas, Point::new(margin, margin));
            canvas.pop_transform();
            self.core.view_mut().big_meter_window_painted();
        } else {
            self.core.paint_pane(pane_of(window), canvas);
        }
        let theme = self.core.view().theme().clone();
        canvas.push_transform(Affine::scale(scale));
        if top > 0.0 {
            let model = self.menu_model();
            let fresh;
            let bar = match self.bar_ref(window) {
                Some(bar) => bar,
                None => {
                    fresh = MenuBar::new();
                    &fresh
                }
            };
            bar.paint(canvas, &theme, &model, size);
        }
        self.paint_overlays(window, canvas, &theme, size);
        canvas.pop_transform();
    }

    /// What floats over a window in logical units (the canvas is scaled): the context menu if it
    /// is open there, and the label of a drag of files while the pointer is over it.
    pub(super) fn paint_overlays(
        &self,
        window: WindowKind,
        canvas: &mut dyn Canvas,
        theme: &atomik_ui::Theme,
        size: Size,
    ) {
        if let Some(open) = &self.context_menu
            && open.window == window
        {
            open.menu.paint(canvas, theme);
        }
        self.paint_inline(window, canvas);
        if let Some(drag) = &self.file_drag
            && !drag.cancelled
            && let Some((over, pos)) = drag.pos
            && over == window
        {
            let text = drag_label(&drag.paths);
            let width = text.chars().count() as f64 * 7.0 + 16.0;
            let at = Point::new(
                (pos.x + 14.0).min((size.width - width).max(0.0)),
                (pos.y + 16.0).min(size.height - 24.0),
            );
            let label = Rect::new(at.x, at.y, at.x + width, at.y + 20.0);
            canvas.fill_with(RoundedRect::from_rect(label, 4.0), theme.browser_row);
            canvas.text(&TextRun::new(
                text,
                Point::new(at.x + 8.0, at.y + 14.0),
                12.0,
                theme.text,
            ));
        }
        self.paint_tooltip(window, canvas, theme, size);
    }
}
