//! No display at all: draws into textures. For tests and measurements.

use std::collections::HashMap;

use smithay::backend::allocator::Fourcc;
use smithay::backend::egl::native::EGLSurfacelessDisplay;
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Offscreen};
use smithay::output::{Mode, Output};
use smithay::utils::{Buffer, Physical, Size};
use tracing::warn;

use super::Submitted;
use crate::render::Element;
use crate::state::OutputState;

pub struct Headless {
    pub renderer: GlesRenderer,
    /// Width, height, refresh rate in Hz.
    wanted: Vec<(i32, i32, i32)>,
    targets: HashMap<String, Target>,
}

struct Target {
    size: Size<i32, Physical>,
    texture: GlesTexture,
    damage: OutputDamageTracker,
    drawn: bool,
}

impl Headless {
    pub fn new(outputs: Vec<(i32, i32, i32)>) -> Result<Self, Box<dyn std::error::Error>> {
        // SAFETY: the surfaceless platform has no native display that could go away.
        let display = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
        let context = EGLContext::new(&display)?;
        // SAFETY: the context is only used on this thread.
        let renderer = unsafe { GlesRenderer::new(context)? };
        Ok(Headless {
            renderer,
            wanted: outputs,
            targets: HashMap::new(),
        })
    }

    pub fn outputs(&self) -> Vec<Output> {
        self.wanted
            .iter()
            .enumerate()
            .map(|(i, (w, h, hz))| {
                let output =
                    super::new_output(&format!("TEST-{}", i + 1), (0, 0), "AEROLITH", "Test", "");
                let mode = Mode {
                    size: (*w, *h).into(),
                    refresh: hz * 1000,
                };
                output.set_preferred(mode);
                output.change_current_state(Some(mode), None, None, None);
                output
            })
            .collect()
    }

    pub fn submit(
        &mut self,
        o: &OutputState,
        elements: &[Element],
        clear: [f32; 4],
    ) -> Option<(Submitted, RenderElementStates)> {
        let size = o.output.current_mode()?.size;
        if self.targets.get(&o.name).is_none_or(|t| t.size != size) {
            let buffer: Size<i32, Buffer> = (size.w, size.h).into();
            let texture = self
                .renderer
                .create_buffer(Fourcc::Abgr8888, buffer)
                .inspect_err(|err| warn!("test output: {err}"))
                .ok()?;
            let damage = OutputDamageTracker::from_output(&o.output);
            self.targets.insert(
                o.name.clone(),
                Target {
                    size,
                    texture,
                    damage,
                    drawn: false,
                },
            );
        }
        let t = self.targets.get_mut(&o.name)?;
        let mut target = self.renderer.bind(&mut t.texture).ok()?;
        let age = t.drawn as usize;
        match t
            .damage
            .render_output(&mut self.renderer, &mut target, age, elements, clear)
        {
            Ok(result) => {
                t.drawn = true;
                let submitted = if result.damage.is_some() {
                    Submitted::Shown
                } else {
                    Submitted::Unchanged
                };
                Some((submitted, result.states))
            }
            Err(err) => {
                warn!("drawing failed: {err}");
                None
            }
        }
    }
}
