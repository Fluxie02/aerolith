//! A window on another desktop, to try things without logging out.

use smithay::backend::drm::DrmNode;
use smithay::backend::egl::{EGLDevice, ffi};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::output::{Mode, Output, Scale};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use smithay::reexports::winit::window::Window;
use smithay::utils::{Physical, Rectangle, Size};
use tracing::warn;

use super::{Backend, Submitted};
use crate::render::Element;
use crate::state::{Aerolith, OutputState};

pub const NAME: &str = "WINDOW-1";

pub struct Winit {
    backend: WinitGraphicsBackend<GlesRenderer>,
    damage: OutputDamageTracker,
    output: Output,
    pub render_node: Option<DrmNode>,
    /// The host tells when it wants the next frame (Wayland hosts only).
    paced: bool,
    waiting: bool,
    /// The window is not on a display yet when it opens.
    rate_known: bool,
}

/// The refresh rate is that of the host's display, as soon as it is known.
fn mode(window: &dyn Window, size: Size<i32, Physical>) -> Mode {
    let rate = window
        .current_monitor()
        .and_then(|m| m.current_video_mode())
        .and_then(|m| m.refresh_rate_millihertz());
    Mode {
        size: (size.w.max(1), size.h.max(1)).into(),
        refresh: rate.map_or(60_000, |r| r.get().clamp(1_000, 1_000_000) as i32),
    }
}

impl Winit {
    pub fn new(handle: &LoopHandle<'static, Aerolith>) -> Result<Self, Box<dyn std::error::Error>> {
        let (mut backend, events) = winit::init::<GlesRenderer>()?;
        backend.window().set_cursor_visible(false);
        backend.window().set_title("AEROLITH");
        let output = super::new_output(NAME, (0, 0), "AEROLITH", "Window", "");
        let mode = mode(backend.window(), backend.window_size());
        output.set_preferred(mode);
        let scale = Scale::Fractional(backend.scale_factor());
        output.change_current_state(Some(mode), None, Some(scale), None);
        let paced = matches!(
            backend.window().window_handle().map(|h| h.as_raw()),
            Ok(RawWindowHandle::Wayland(_))
        );
        let damage = OutputDamageTracker::from_output(&output);
        let render_node = EGLDevice::device_for_display(backend.renderer().egl_context().display())
            .ok()
            .filter(|d| !d.is_software())
            .and_then(|d| d.try_get_render_node().ok().flatten());
        handle.insert_source(events, |event, _, state| match event {
            WinitEvent::Resized { size, scale_factor } => state.window_resized(size, scale_factor),
            WinitEvent::Input(event) => state.process_input(event),
            WinitEvent::CloseRequested => state.signal.stop(),
            WinitEvent::Redraw => {
                if let Backend::Winit(b) = &mut state.backend {
                    if !std::mem::replace(&mut b.rate_known, true) {
                        let (size, scale) = (b.backend.window_size(), b.backend.scale_factor());
                        state.window_resized(size, scale);
                    }
                    let Backend::Winit(b) = &mut state.backend else {
                        return;
                    };
                    if std::mem::take(&mut b.waiting) {
                        if let Some(i) = state.output_index(NAME) {
                            state.refresh_passed(i);
                        }
                        return;
                    }
                    b.damage = OutputDamageTracker::from_output(&b.output);
                }
                state.queue_redraw_all();
            }
            // Super+Tab on the host leaves keys pressed here otherwise.
            WinitEvent::Focus(false) => state.release_all_keys(),
            WinitEvent::Focus(true) => {}
        })?;
        let mut winit = Winit {
            backend,
            damage,
            output,
            render_node,
            paced,
            waiting: false,
            rate_known: false,
        };
        if paced && winit.make_current() {
            // The default makes the swap wait for the host, and with it the
            // whole event loop.
            // SAFETY: the context and its surface are current on this thread.
            unsafe { ffi::egl::SwapInterval(winit.display(), 0) };
        }
        Ok(winit)
    }

    fn display(&mut self) -> ffi::egl::types::EGLDisplay {
        **self
            .backend
            .renderer()
            .egl_context()
            .display()
            .get_display_handle()
    }

    /// The buffer age and the swap interval can only be asked and set while the
    /// window is current; uploading a texture makes it not so.
    fn make_current(&mut self) -> bool {
        let display = self.display();
        let context = self.backend.renderer().egl_context().get_context_handle();
        let surface = self.backend.egl_surface().get_surface_handle();
        // SAFETY: the handles are owned by `self.backend` and only used on this
        // thread. The renderer makes current what it needs before each use.
        unsafe { ffi::egl::MakeCurrent(display, surface, surface, context) != ffi::egl::FALSE }
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        self.backend.renderer()
    }

    pub fn output(&self) -> Output {
        self.output.clone()
    }

    pub fn submit(
        &mut self,
        _: &OutputState,
        elements: &[Element],
        clear: [f32; 4],
    ) -> Option<(Submitted, RenderElementStates)> {
        let age = if self.make_current() {
            self.backend.buffer_age().unwrap_or(0)
        } else {
            0
        };
        let (damage, states) = {
            let (renderer, mut target) = self
                .backend
                .bind()
                .inspect_err(|e| warn!("window: {e}"))
                .ok()?;
            let result = self
                .damage
                .render_output(renderer, &mut target, age, elements, clear)
                .inspect_err(|e| warn!("drawing failed: {e}"))
                .ok()?;
            (result.damage.cloned(), result.states)
        };
        let Some(damage) = damage else {
            return Some((Submitted::Unchanged, states));
        };
        let damage: Vec<Rectangle<i32, Physical>> = damage;
        if let Err(err) = self.backend.submit(Some(&damage)) {
            warn!("window: {err}");
            return None;
        }
        if !self.paced {
            return Some((Submitted::Shown, states));
        }
        // Comes back as a redraw event once the host is ready for a frame. A
        // hidden window gets none, and then nothing is drawn.
        self.waiting = true;
        self.backend.window().request_redraw();
        Some((Submitted::Queued { scanned_out: false }, states))
    }
}

impl Aerolith {
    fn window_resized(&mut self, size: Size<i32, Physical>, scale: f64) {
        if let Some(i) = self.output_index(NAME) {
            let Backend::Winit(b) = &self.backend else {
                return;
            };
            let mode = mode(b.backend.window(), size);
            let output = &self.outputs[i].output;
            if output.current_mode() == Some(mode)
                && output.current_scale().fractional_scale() == scale
            {
                return;
            }
            for old in output.modes() {
                output.delete_mode(old);
            }
            output.set_preferred(mode);
            output.change_current_state(Some(mode), None, Some(Scale::Fractional(scale)), None);
            self.place_outputs();
            self.outputs_changed();
        }
    }
}
