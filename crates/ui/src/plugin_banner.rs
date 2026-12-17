//! The project banner of the plugin flow: a strip the app shows above the rack.
//!
//! ```text
//! This project uses 3 third-party plugins                       [LOAD] [OPEN WITHOUT]
//! ```
//!
//! * [`BannerKind::ProjectUsesPlugins`]: a project that uses plugins was opened while plugins
//!   are off or some are missing, so it opened with stand-ins. `LOAD` emits
//!   [`PluginBannerAction::Load`] (the app turns plugins on if they are off and loads them);
//!   `OPEN WITHOUT` keeps the stand-ins
//!   ([`PluginBannerAction::OpenWithout`]). Either hides the banner.
//! * [`BannerKind::UncleanExit`]: the crash journal says Atomik ended unexpectedly while these
//!   plugins were loaded. `DISABLE` blacklists them ([`PluginBannerAction::DisableCrashed`]),
//!   `KEEP` leaves them ([`PluginBannerAction::KeepCrashed`]), both hide the banner;
//!   `OPEN RECOVERY` (when a recovery snapshot exists) emits
//!   [`PluginBannerAction::OpenRecovery`] and leaves the question open; `REPORT` emits
//!   [`PluginBannerAction::ReportCrash`] (the app opens a prefilled issue form in the browser)
//!   and leaves the question open too.
//!
//! * [`BannerKind::InternalError`]: an error inside the interface was contained and the app kept
//!   running; a recovery copy was saved. `SAVE` emits [`PluginBannerAction::SaveProject`] (the app
//!   runs File > Save) and leaves the notice up; `DISMISS` ([`PluginBannerAction::DismissError`])
//!   hides it. When the errors repeat ([`BannerKind::InternalError::halted`]) the window is
//!   paused and only `SAVE` is offered.
//!
//! * [`BannerKind::RendersPending`]: a save waits for the renders of ARA edits (the window stays
//!   alive meanwhile). `SAVE NOW` emits [`PluginBannerAction::SaveNow`]: the save goes on with
//!   the renders as they are, and the edits not rendered yet are saved as out of date. The app
//!   hides the strip when the save starts.
//!
//! Hosting: `set_bounds` (only the width and the top-left matter), `show`, `handle`, `paint`,
//! `height` (0 while hidden, else the strip, so lay the rack out below it).

use crate::action::UiAction;
use crate::canvas::{Align, Canvas};
use crate::event::{PointerButton, UiEvent};
use crate::paint::fit_label;
use crate::plugin_data::PluginBannerAction;
use crate::seq_paint::{self as sp, SeqTheme};
use crate::theme::Theme;
use crate::tooltip::Help;
use vello::kurbo::{Affine, Point, Rect};

/// Height of the banner strip.
pub const BAR_HEIGHT: f64 = 40.0;
const PAD: f64 = 14.0;
const BTN_H: f64 = 24.0;
const GAP: f64 = 8.0;

/// What the banner says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BannerKind {
    /// The project uses `count` third-party plugins and opened with stand-ins.
    ProjectUsesPlugins {
        /// How many plugins the project uses.
        count: usize,
    },
    /// The last session ended unexpectedly while these plugins were loaded.
    UncleanExit {
        /// Their names.
        plugins: Vec<String>,
        /// A recovery snapshot exists.
        has_recovery: bool,
    },
    /// An error inside the interface was contained; the app is still running.
    InternalError {
        /// The errors repeat: the window's content is paused and only SAVE is offered.
        halted: bool,
    },
    /// A save waits for the renders of ARA edits.
    RendersPending {
        /// How many edits still have a render to make.
        edits: usize,
        /// How far the render that runs is, in percent.
        percent: u8,
    },
}

/// The banner. See the module documentation.
#[derive(Debug)]
pub struct PluginBannerView {
    st: SeqTheme,
    bounds: Rect,
    scale: f64,
    kind: Option<BannerKind>,
    hover: Option<Point>,
    repaint: bool,
}

impl PluginBannerView {
    /// Switches to `theme` and repaints.
    pub fn set_theme(&mut self, theme: Theme) {
        self.st = SeqTheme::from_theme(&theme);
        self.repaint = true;
    }

    /// A hidden banner.
    pub fn new(theme: Theme) -> Self {
        Self {
            st: SeqTheme::from_theme(&theme),
            bounds: Rect::new(0.0, 0.0, 900.0, BAR_HEIGHT),
            scale: 1.0,
            kind: None,
            hover: None,
            repaint: true,
        }
    }

    /// Places the banner: its width and top-left corner (logical pixels).
    pub fn set_bounds(&mut self, bounds: Rect) {
        if bounds != self.bounds {
            self.bounds = bounds;
            self.repaint = true;
        }
    }

    /// Sets the display scale factor.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.max(0.1);
        self.repaint = true;
    }

    /// Shows the banner.
    pub fn show(&mut self, kind: BannerKind) {
        self.kind = Some(kind);
        self.repaint = true;
    }

    /// Hides the banner.
    pub fn hide(&mut self) {
        if self.kind.take().is_some() {
            self.repaint = true;
        }
    }

    /// Whether the banner is shown.
    pub fn is_visible(&self) -> bool {
        self.kind.is_some()
    }

    /// What the banner says.
    pub fn kind(&self) -> Option<&BannerKind> {
        self.kind.as_ref()
    }

    /// True when something changed since the last [`Self::paint`].
    pub fn needs_repaint(&self) -> bool {
        self.repaint
    }

    /// The banner's height: 0 while hidden, else the strip.
    pub fn height(&self) -> f64 {
        if self.kind.is_some() { BAR_HEIGHT } else { 0.0 }
    }

    fn bar(&self) -> Rect {
        Rect::new(
            self.bounds.x0,
            self.bounds.y0,
            self.bounds.x1,
            self.bounds.y0 + BAR_HEIGHT,
        )
    }

    /// Buttons from the right: each is (width, index in the order they are listed).
    fn right_buttons(&self, widths: &[f64]) -> Vec<Rect> {
        let bar = self.bar();
        let mut x = bar.x1 - PAD;
        let y = bar.y0 + (BAR_HEIGHT - BTN_H) / 2.0;
        let mut rects: Vec<Rect> = widths
            .iter()
            .rev()
            .map(|w| {
                let r = Rect::new(x - w, y, x, y + BTN_H);
                x -= w + GAP;
                r
            })
            .collect();
        rects.reverse();
        rects
    }

    fn project_buttons(&self) -> Option<[Rect; 2]> {
        matches!(self.kind, Some(BannerKind::ProjectUsesPlugins { .. })).then(|| {
            let r = self.right_buttons(&[70.0, 120.0]);
            [r[0], r[1]]
        })
    }

    /// The buttons of the unclean-exit banner, left to right: REPORT, DISABLE, KEEP and, when a
    /// snapshot exists, OPEN RECOVERY.
    fn crash_buttons(&self) -> Option<(Rect, Rect, Rect, Option<Rect>)> {
        let Some(BannerKind::UncleanExit { has_recovery, .. }) = &self.kind else {
            return None;
        };
        if *has_recovery {
            let r = self.right_buttons(&[80.0, 80.0, 70.0, 130.0]);
            Some((r[0], r[1], r[2], Some(r[3])))
        } else {
            let r = self.right_buttons(&[80.0, 80.0, 70.0]);
            Some((r[0], r[1], r[2], None))
        }
    }

    /// The REPORT button of the unclean-exit banner.
    pub fn report_rect(&self) -> Option<Rect> {
        self.crash_buttons().map(|b| b.0)
    }

    /// The LOAD button.
    pub fn load_rect(&self) -> Option<Rect> {
        self.project_buttons().map(|b| b[0])
    }

    /// The OPEN WITHOUT button.
    pub fn open_without_rect(&self) -> Option<Rect> {
        self.project_buttons().map(|b| b[1])
    }

    /// The DISABLE button of the unclean-exit banner.
    pub fn disable_rect(&self) -> Option<Rect> {
        self.crash_buttons().map(|b| b.1)
    }

    /// The KEEP button of the unclean-exit banner.
    pub fn keep_rect(&self) -> Option<Rect> {
        self.crash_buttons().map(|b| b.2)
    }

    /// The OPEN RECOVERY button of the unclean-exit banner (when a snapshot exists).
    pub fn recovery_rect(&self) -> Option<Rect> {
        self.crash_buttons().and_then(|b| b.3)
    }

    fn error_buttons(&self) -> Option<(Rect, Option<Rect>)> {
        let Some(BannerKind::InternalError { halted }) = &self.kind else {
            return None;
        };
        if *halted {
            let r = self.right_buttons(&[80.0]);
            Some((r[0], None))
        } else {
            let r = self.right_buttons(&[80.0, 90.0]);
            Some((r[0], Some(r[1])))
        }
    }

    /// The SAVE button of the internal-error notice.
    pub fn save_rect(&self) -> Option<Rect> {
        self.error_buttons().map(|b| b.0)
    }

    /// The DISMISS button of the internal-error notice (not offered while the window is paused).
    pub fn dismiss_rect(&self) -> Option<Rect> {
        self.error_buttons().and_then(|b| b.1)
    }

    fn wait_button(&self) -> Option<Rect> {
        matches!(self.kind, Some(BannerKind::RendersPending { .. }))
            .then(|| self.right_buttons(&[110.0])[0])
    }

    /// The SAVE NOW button of the notice a save shows while it waits for ARA renders.
    pub fn save_now_rect(&self) -> Option<Rect> {
        self.wait_button()
    }

    /// What the button under `pos` does, for its tooltip.
    pub fn help_at(&self, pos: Point) -> Option<Help> {
        let text = |label: &str| match label {
            "LOAD" => "Load the plugins this project uses",
            "OPEN WITHOUT" => {
                "Open the project without its plugins: their devices stay as stand-ins"
            }
            "DISABLE" => "Disable the plugins that were loaded when Atomik ended",
            "KEEP" => "Keep those plugins enabled",
            "REPORT" => {
                "Open a problem report on GitHub in your browser, with the crash reason filled in. You read and edit it first, and nothing is sent unless you submit it"
            }
            "SAVE" => "Save the project now",
            "SAVE NOW" => {
                "Save now with the renders as they are: the edits not rendered yet are saved as out of date"
            }
            "DISMISS" => "Hide this notice",
            _ => "Open the recovery copy saved before Atomik ended",
        };
        self.button_list()
            .into_iter()
            .find(|(rect, _, _)| rect.contains(pos))
            .map(|(rect, label, _)| Help::new(rect, text(label)))
    }

    /// Handles one event and returns what the app must do.
    pub fn handle(&mut self, event: &UiEvent) -> Vec<UiAction> {
        let mut out = Vec::new();
        match event {
            UiEvent::ScaleChanged(s) => self.set_scale(*s),
            UiEvent::PointerMove { pos, .. } => {
                self.hover = Some(*pos);
                self.repaint = true;
            }
            UiEvent::PointerLeave => {
                self.hover = None;
                self.repaint = true;
            }
            UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                ..
            } if self.kind.is_some() => self.pointer_down(*pos, &mut out),
            _ => {}
        }
        out
    }

    fn pointer_down(&mut self, pos: Point, out: &mut Vec<UiAction>) {
        self.repaint = true;
        let emit = |out: &mut Vec<UiAction>, a: PluginBannerAction| {
            out.push(UiAction::PluginBanner(a));
        };
        if self.load_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::Load);
            self.hide();
        } else if self.open_without_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::OpenWithout);
            self.hide();
        } else if self.disable_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::DisableCrashed);
            self.hide();
        } else if self.keep_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::KeepCrashed);
            self.hide();
        } else if self.recovery_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::OpenRecovery);
        } else if self.report_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::ReportCrash);
        } else if self.save_now_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::SaveNow);
        } else if self.save_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::SaveProject);
        } else if self.dismiss_rect().is_some_and(|r| r.contains(pos)) {
            emit(out, PluginBannerAction::DismissError);
            self.hide();
        }
    }

    /// Paints the banner (nothing while hidden).
    pub fn paint(&self, c: &mut dyn Canvas) {
        let Some(kind) = &self.kind else { return };
        let st = &self.st;
        let t = &st.base;
        let accent = t.highlight;
        c.push_transform(Affine::scale(self.scale));
        let all = Rect::new(
            self.bounds.x0,
            self.bounds.y0,
            self.bounds.x1,
            self.bounds.y0 + self.height(),
        );
        c.push_clip(&all.into());
        let bar = self.bar();
        sp::rect(c, bar, st.header);
        sp::line(c, bar.x0, bar.y0 + 0.5, bar.x1, bar.y0 + 0.5, accent);
        sp::line(c, bar.x0, bar.y1 - 0.5, bar.x1, bar.y1 - 0.5, st.separator);
        let hovered = |r: Rect| self.hover.is_some_and(|p| r.contains(p));
        let text = match kind {
            BannerKind::ProjectUsesPlugins { count, .. } => format!(
                "This project uses {count} third-party plugin{}",
                if *count == 1 { "" } else { "s" }
            ),
            BannerKind::UncleanExit { plugins, .. } if plugins.is_empty() => {
                "Atomik ended unexpectedly last time; a recovery copy of your project is available"
                    .to_string()
            }
            BannerKind::UncleanExit { plugins, .. } => format!(
                "Atomik ended unexpectedly while these plugins were loaded: {}",
                plugins.join(", ")
            ),
            BannerKind::InternalError { halted: false } => {
                "Internal error: a recovery copy was saved. Save your work and restart Atomik"
                    .to_string()
            }
            BannerKind::InternalError { halted: true } => {
                "Repeated internal errors: this window is paused. Save your work and restart Atomik"
                    .to_string()
            }
            BannerKind::RendersPending { edits, percent } => crate::i18n::tf(
                "The save waits for the ARA renders ({n} to go, {p}%)",
                &[("n", &edits.to_string()), ("p", &percent.to_string())],
            ),
        };
        let leftmost = self
            .button_list()
            .iter()
            .map(|b| b.0.x0)
            .fold(bar.x1, f64::min);
        let width = leftmost - bar.x0 - PAD * 2.0;
        sp::label(
            c,
            &fit_label(&text, width.max(100.0), 10.0),
            bar.x0 + PAD,
            bar.y0 + 24.0,
            10.0,
            t.text,
            Align::Start,
        );
        for (rect, label, lit) in self.button_list() {
            sp::button(c, st, rect, label, lit.then_some(accent), hovered(rect));
        }
        c.pop_clip();
        c.pop_transform();
    }

    fn button_list(&self) -> Vec<(Rect, &'static str, bool)> {
        let mut v = Vec::new();
        if let (Some(a), Some(b)) = (self.load_rect(), self.open_without_rect()) {
            v.push((a, "LOAD", false));
            v.push((b, "OPEN WITHOUT", false));
        }
        if let Some((report, a, b, r)) = self.crash_buttons() {
            v.push((report, "REPORT", false));
            v.push((a, "DISABLE", false));
            v.push((b, "KEEP", false));
            if let Some(r) = r {
                v.push((r, "OPEN RECOVERY", false));
            }
        }
        if let Some(r) = self.save_now_rect() {
            v.push((r, "SAVE NOW", true));
        }
        if let Some((save, dismiss)) = self.error_buttons() {
            v.push((save, "SAVE", false));
            if let Some(dismiss) = dismiss {
                v.push((dismiss, "DISMISS", false));
            }
        }
        v
    }
}
