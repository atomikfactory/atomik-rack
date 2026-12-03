//! The preset pop-up of a plugin window's strip, on the winit thread.
//!
//! The name on the strip ([`atomik_ui::PluginLearnStrip`]) opens the list of the plugin's presets
//! as a small borderless window of its own, placed right under the strip at the name, drawn by
//! [`atomik_ui::PluginPresetPopup`] (the app core owns that view: what it shows and what a choice
//! does are the core's business and are tested there). One pop-up is open at a time. It owns the
//! keyboard while it is open, so arrows, typing, Enter and Esc go to it.
//!
//! It closes on Esc, on a choice, on a click anywhere outside it (the window loses the focus), and
//! when the core closes it (the editor closed, say). On Windows the window is owned by the strip's
//! window so it stays above it; elsewhere it asks to be on top. When the system cannot make the
//! window, the name falls back to the preset list of the parameter pane.
//!
//! Like the rest of the platform layer the window is not unit-tested; the placement is.

use super::gpu::{FrameResult, GpuContext, WindowSurface};
use super::learn_strips::Frame;
use crate::app_core::AppCore;
use crate::session::{LiveSession, SystemBackend};
use crate::translate::{self, ModifierTracker};
use crate::windows::DocId;
use atomik_model::DeviceKey;
use atomik_ui::kurbo::Point;
use atomik_ui::{PointerButton, SceneCanvas, TextEngine, UiEvent};
use std::sync::Arc;
use vello::Scene;
use vello::peniko::Color;
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId, WindowLevel};

#[cfg(windows)]
use winit::platform::windows::WindowAttributesExtWindows;

type Core = AppCore<LiveSession<SystemBackend>>;

/// What a strip asks for when its preset name is clicked.
#[derive(Debug, Clone)]
pub(super) struct PopupRequest {
    /// The song the plugin belongs to.
    pub doc: DocId,
    /// The plugin device.
    pub device: DeviceKey,
    /// The pop-up's top-left corner on the screen: left edge of the name, bottom of the strip.
    pub at: (i32, i32),
    /// The scale factor of the strip's screen.
    pub scale: f64,
    /// The strip's window (a `HWND`, Windows only).
    pub owner: Option<isize>,
}

/// Where the pop-up of `size` goes for a request at `at`: on the screen that holds `at`, pushed
/// back inside it (the right edge and the bottom edge); a place on no known screen is kept.
pub(super) fn popup_place(at: (i32, i32), size: (u32, u32), screens: &[Frame]) -> (i32, i32) {
    let Some(&(sx, sy, sw, sh)) = screens.iter().find(|&&(sx, sy, sw, sh)| {
        at.0 >= sx && at.1 >= sy && at.0 < sx + sw as i32 && at.1 < sy + sh as i32
    }) else {
        return at;
    };
    let x = at.0.min(sx + sw as i32 - size.0 as i32).max(sx);
    let y = at.1.min(sy + sh as i32 - size.1 as i32).max(sy);
    (x, y)
}

/// The open pop-up window.
struct Open {
    /// Dropped before `window`: the surface keeps its own handle to the window.
    surface: Option<WindowSurface>,
    window: Arc<Window>,
    scene: Scene,
    doc: DocId,
    scale: f64,
    size: (u32, u32),
    pointer: Option<Point>,
    modifiers: ModifierTracker,
}

/// The pop-up of the strips (at most one).
#[derive(Default)]
pub(super) struct PresetPopupWindow {
    open: Option<Open>,
}

impl PresetPopupWindow {
    /// Whether the pop-up is open.
    pub(super) fn any(&self) -> bool {
        self.open.is_some()
    }

    /// The song the open pop-up belongs to.
    pub(super) fn doc(&self) -> Option<DocId> {
        self.open.as_ref().map(|o| o.doc)
    }

    /// The song whose pop-up window `id` is.
    pub(super) fn doc_of(&self, id: WindowId) -> Option<DocId> {
        self.open
            .as_ref()
            .filter(|o| o.window.id() == id)
            .map(|o| o.doc)
    }

    /// Lets go of the surface (the graphics device was lost).
    pub(super) fn drop_surfaces(&mut self) {
        if let Some(o) = self.open.as_mut() {
            o.surface = None;
        }
    }

    /// Gives the pop-up a surface on the new context and paints it.
    pub(super) fn recreate_surfaces(
        &mut self,
        gpu: &mut GpuContext,
        text: &mut TextEngine,
        core: Option<&mut Core>,
    ) -> Result<(), String> {
        if let (Some(o), Some(core)) = (self.open.as_mut(), core) {
            o.surface = Some(gpu.create_surface(Arc::clone(&o.window), o.size.0, o.size.1, 1.0)?);
            paint(gpu, text, o, core);
        }
        Ok(())
    }

    /// Opens the pop-up for `request` (the core already holds its list); a window the system
    /// cannot make sends the list to the parameter pane instead.
    pub(super) fn open(
        &mut self,
        event_loop: &ActiveEventLoop,
        gpu: &mut GpuContext,
        text: &mut TextEngine,
        core: &mut Core,
        request: &PopupRequest,
    ) {
        self.close();
        if !core.plugin_preset_popup().is_open() {
            return;
        }
        let scale = request.scale.max(0.1);
        core.plugin_preset_popup_mut().set_scale(scale);
        let logical = core.plugin_preset_popup().size();
        let size = (
            (logical.width * scale).round().max(1.0) as u32,
            (logical.height * scale).round().max(1.0) as u32,
        );
        let screens: Vec<Frame> = event_loop
            .available_monitors()
            .map(|m| {
                let (p, s) = (m.position(), m.size());
                (p.x, p.y, s.width, s.height)
            })
            .collect();
        let at = popup_place(request.at, size, &screens);
        let attributes = Window::default_attributes()
            .with_title("Presets")
            .with_decorations(false)
            .with_resizable(false)
            .with_active(true)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_position(PhysicalPosition::new(at.0, at.1))
            .with_inner_size(PhysicalSize::new(size.0, size.1));
        #[cfg(windows)]
        let attributes = {
            let attributes = attributes.with_skip_taskbar(true);
            match request.owner {
                Some(hwnd) => attributes.with_owner_window(hwnd),
                None => attributes,
            }
        };
        #[cfg(all(unix, not(target_os = "macos")))]
        let attributes = {
            use winit::platform::x11::{WindowAttributesExtX11, WindowType};
            attributes.with_x11_window_type(vec![WindowType::PopupMenu])
        };
        #[cfg(not(windows))]
        let _ = request.owner;
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                log::warn!("the preset pop-up of a plugin window could not open: {e}");
                core.open_plugin_presets_in_pane(&request.device);
                return;
            }
        };
        window.set_ime_allowed(true);
        window.focus_window();
        let surface = match gpu.create_surface(Arc::clone(&window), size.0, size.1, 1.0) {
            Ok(s) => Some(s),
            Err(e) => {
                log::warn!("the preset pop-up has no surface: {e}");
                None
            }
        };
        let mut open = Open {
            surface,
            window,
            scene: Scene::new(),
            doc: request.doc,
            scale,
            size,
            pointer: None,
            modifiers: ModifierTracker::default(),
        };
        paint(gpu, text, &mut open, core);
        self.open = Some(open);
    }

    /// Closes the window.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// Once per tick: the window goes when the core closed the pop-up, and repaints when the
    /// view changed.
    pub(super) fn sync(&mut self, gpu: &mut GpuContext, text: &mut TextEngine, core: &mut Core) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if !core.plugin_preset_popup().is_open() {
            self.open = None;
            return;
        }
        if core.plugin_preset_popup().needs_repaint() {
            paint(gpu, text, open, core);
        }
    }

    /// The pop-up window's own events.
    pub(super) fn event(
        &mut self,
        gpu: &mut GpuContext,
        text: &mut TextEngine,
        event: WindowEvent,
        core: &mut Core,
        os: atomik_ui::keymap::Os,
    ) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let scale = open.scale;
        let ui = match event {
            WindowEvent::CursorMoved { position, .. } => {
                let pos = translate::logical(position, scale);
                open.pointer = Some(pos);
                Some(UiEvent::PointerMove {
                    pos,
                    modifiers: open.modifiers.current(),
                })
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => open.pointer.map(|pos| UiEvent::PointerDown {
                pos,
                button: PointerButton::Primary,
                modifiers: open.modifiers.current(),
                clicks: 1,
            }),
            WindowEvent::MouseWheel { delta, .. } => open.pointer.map(|pos| UiEvent::Wheel {
                delta: translate::wheel(delta, scale),
                pos,
                modifiers: open.modifiers.current(),
            }),
            WindowEvent::ModifiersChanged(m) => {
                open.modifiers.update(m.state());
                None
            }
            WindowEvent::KeyboardInput { event, .. } => Some(UiEvent::Key {
                key: translate::key_event(
                    &event.logical_key,
                    &event.physical_key,
                    open.modifiers.current(),
                    os,
                ),
                modifiers: open.modifiers.current(),
                pressed: event.state.is_pressed(),
            }),
            WindowEvent::Ime(ime) => Some(translate::ime(&ime)),
            // A click outside, or another window taking the focus, closes the pop-up.
            WindowEvent::Focused(false) | WindowEvent::CloseRequested => {
                core.close_plugin_preset_popup();
                None
            }
            WindowEvent::RedrawRequested => {
                paint(gpu, text, open, core);
                None
            }
            WindowEvent::Resized(size) => {
                if let Some(surface) = open.surface.as_mut() {
                    gpu.resize(surface, size.width, size.height);
                }
                paint(gpu, text, open, core);
                None
            }
            _ => None,
        };
        if let Some(ui) = ui {
            core.plugin_preset_popup_event(&ui);
        }
        self.sync(gpu, text, core);
    }
}

fn paint(gpu: &mut GpuContext, text: &mut TextEngine, open: &mut Open, core: &mut Core) {
    open.scene.reset();
    {
        let mut canvas = SceneCanvas::new(&mut open.scene, text);
        core.plugin_preset_popup().paint(&mut canvas);
    }
    let Some(surface) = open.surface.as_mut() else {
        return;
    };
    if gpu.render(surface, &open.scene, Color::BLACK) == FrameResult::Presented {
        core.plugin_preset_popup_mut().painted();
    } else {
        open.window.request_redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Frame = (0, 0, 1920, 1080);

    #[test]
    fn the_popup_drops_from_the_strip_where_there_is_room() {
        assert_eq!(popup_place((300, 200), (320, 300), &[SCREEN]), (300, 200));
    }

    #[test]
    fn the_popup_is_pushed_back_inside_the_screen() {
        assert_eq!(popup_place((1800, 200), (320, 300), &[SCREEN]), (1600, 200));
        assert_eq!(popup_place((300, 1000), (320, 300), &[SCREEN]), (300, 780));
    }

    #[test]
    fn the_popup_stays_on_the_screen_of_its_strip() {
        let right = (1920, 0, 1920, 1080);
        assert_eq!(
            popup_place((3800, 100), (320, 300), &[SCREEN, right]),
            (3520, 100)
        );
        assert_eq!(
            popup_place((5000, 5000), (320, 300), &[SCREEN]),
            (5000, 5000)
        );
    }
}
