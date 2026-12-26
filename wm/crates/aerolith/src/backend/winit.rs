//! A window on another desktop, to try things without logging out.

use smithay::backend::drm::DrmNode;
use smithay::backend::egl::EGLDevice;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::winit::{self, WinitEvent, WinitGraphicsBackend};
use smithay::output::{Mode, Output};
use smithay::reexports::calloop::LoopHandle;
use smithay::utils::{Physical, Rectangle, Size};
use tracing::warn;

use super::{Backend, Submitted};
use crate::render::Element;
use crate::state::{Aerolith, OutputState};

const NAME: &str = "WINDOW-1";

pub struct Winit {
    backend: WinitGraphicsBackend<GlesRenderer>,
    damage: OutputDamageTracker,
    output: Output,
    pub render_node: Option<DrmNode>,
}

fn mode(size: Size<i32, Physical>) -> Mode {
    // The host decides the real pace; this only limits how often we draw.
    Mode {
        size: (size.w.max(1), size.h.max(1)).into(),
        refresh: 60_000,
    }
}

impl Winit {
    pub fn new(handle: &LoopHandle<'static, Aerolith>) -> Result<Self, Box<dyn std::error::Error>> {
        let (mut backend, events) = winit::init::<GlesRenderer>()?;
        backend.window().set_cursor_visible(false);
        backend.window().set_title("AEROLITH");
        let output = super::new_output(NAME, (0, 0), "AEROLITH", "Window", "");
        let mode = mode(backend.window_size());
        output.set_preferred(mode);
        output.change_current_state(Some(mode), None, None, None);
        let damage = OutputDamageTracker::from_output(&output);
        let render_node = EGLDevice::device_for_display(backend.renderer().egl_context().display())
            .ok()
            .filter(|d| !d.is_software())
            .and_then(|d| d.try_get_render_node().ok().flatten());
        handle.insert_source(events, |event, _, state| match event {
            WinitEvent::Resized { size, .. } => state.window_resized(size),
            WinitEvent::Input(event) => state.process_input(event),
            WinitEvent::CloseRequested => state.signal.stop(),
            WinitEvent::Redraw => {
                if let Backend::Winit(b) = &mut state.backend {
                    b.damage = OutputDamageTracker::from_output(&b.output);
                }
                state.queue_redraw_all();
            }
            // Super+Tab on the host leaves keys pressed here otherwise.
            WinitEvent::Focus(false) => state.release_all_keys(),
            WinitEvent::Focus(true) => {}
        })?;
        Ok(Winit {
            backend,
            damage,
            output,
            render_node,
        })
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
        let age = self.backend.buffer_age().unwrap_or(0);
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
        Some((Submitted::Shown, states))
    }
}

impl Aerolith {
    fn window_resized(&mut self, size: Size<i32, Physical>) {
        if let Some(i) = self.output_index(NAME) {
            let mode = mode(size);
            let output = &self.outputs[i].output;
            if output.current_mode() == Some(mode) {
                return;
            }
            for old in output.modes() {
                output.delete_mode(old);
            }
            output.set_preferred(mode);
            output.change_current_state(Some(mode), None, None, None);
            self.place_outputs();
            self.outputs_changed();
        }
    }
}
