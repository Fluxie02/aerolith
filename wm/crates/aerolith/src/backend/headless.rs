//! No display at all: draws into textures, and plays the display with a timer.
//! For tests and measurements.

use std::collections::HashMap;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::egl::native::EGLSurfacelessDisplay;
use smithay::backend::egl::{EGLContext, EGLDisplay};
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Offscreen};
use smithay::output::{Mode, Output};
use smithay::reexports::calloop::LoopHandle;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::utils::{Buffer, Clock, Monotonic, Physical, Size};
use tracing::warn;

use super::{Backend, InFlight, Shown, Submitted};
use crate::render::Element;
use crate::state::{Aerolith, OutputState};

pub struct Headless {
    pub renderer: GlesRenderer,
    /// Width, height, refresh rate in Hz.
    wanted: Vec<(i32, i32, i32)>,
    handle: LoopHandle<'static, Aerolith>,
    clock: Clock<Monotonic>,
    targets: HashMap<String, Target>,
}

struct Target {
    /// A moment at which the display would have taken a picture.
    vblank: Option<Duration>,
    sequence: u64,
    in_flight: Option<InFlight>,
    size: Size<i32, Physical>,
    texture: GlesTexture,
    damage: OutputDamageTracker,
    drawn: bool,
}

impl Headless {
    pub fn new(
        handle: &LoopHandle<'static, Aerolith>,
        outputs: Vec<(i32, i32, i32)>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        // SAFETY: the surfaceless platform has no native display that could go away.
        let display = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
        let context = EGLContext::new(&display)?;
        // SAFETY: the context is only used on this thread.
        let renderer = unsafe { GlesRenderer::new(context)? };
        Ok(Headless {
            renderer,
            wanted: outputs,
            handle: handle.clone(),
            clock: Clock::new(),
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
        in_flight: impl FnOnce(&RenderElementStates) -> InFlight,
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
                    vblank: None,
                    sequence: 0,
                    in_flight: None,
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
        let result = t
            .damage
            .render_output(&mut self.renderer, &mut target, age, elements, clear)
            .inspect_err(|err| warn!("drawing failed: {err}"))
            .ok()?;
        t.drawn = true;
        if result.damage.is_none() {
            return Some((Submitted::Unchanged, result.states));
        }
        t.in_flight = Some(in_flight(&result.states));
        let now: Duration = self.clock.now().into();
        let interval = o.refresh_interval();
        let last = t.vblank.unwrap_or(now);
        let refreshes = (now - last).as_nanos() / interval.as_nanos() + 1;
        t.sequence += refreshes as u64;
        let next = last + interval * refreshes as u32;
        t.vblank = Some(next);
        let (name, timer) = (o.name.clone(), Timer::from_duration(next - now));
        let armed = self.handle.insert_source(timer, move |_, _, state| {
            state.test_vblank(&name);
            TimeoutAction::Drop
        });
        armed.ok()?;
        Some((Submitted::Queued { scanned_out: false }, result.states))
    }
}

impl Aerolith {
    fn test_vblank(&mut self, output: &str) {
        let Some(i) = self.output_index(output) else {
            return;
        };
        let Backend::Headless(b) = &mut self.backend else {
            return;
        };
        let Some(t) = b.targets.get_mut(output) else {
            return;
        };
        let shown = Shown {
            time: t.vblank.unwrap_or_default().into(),
            exact: true,
            variable: false,
            sequence: t.sequence,
        };
        let frame = t.in_flight.take();
        self.frame_shown(i, frame, shown);
    }
}
