//! Where pictures go and input comes from.

pub mod headless;
pub mod tty;
pub mod winit;

use aerolith_config::Input;
use smithay::backend::allocator::Fourcc;
use smithay::backend::drm::DrmNode;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::renderer::{ImportDma, ImportEgl, ImportMemWl};
use smithay::desktop::utils::OutputPresentationFeedback;
use smithay::input::keyboard::LedState;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
use smithay::utils::{Monotonic, Time};
use smithay::wayland::dmabuf::DmabufFeedbackBuilder;
use smithay::wayland::drm_syncobj::DrmSyncobjState;
use smithay::wayland::presentation::Refresh;
use tracing::{info, warn};

use crate::render::{Element, Feedback};
use crate::state::{Aerolith, OutputState};

pub enum Backend {
    /// Taken out of the state while it draws.
    Busy,
    Headless(Box<headless::Headless>),
    Winit(Box<winit::Winit>),
    Tty(Box<tty::Tty>),
}

/// Travels with a frame until the display shows it.
pub struct InFlight {
    pub feedback: OutputPresentationFeedback,
    /// Drawn while the session was locked.
    pub locked: bool,
}

/// What became of a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Submitted {
    /// On its way; a vblank event follows.
    Queued { scanned_out: bool },
    /// Shown, without a vblank to tell when.
    Shown,
    /// Nothing changed on this output.
    Unchanged,
    /// Only the pointer moved, and it waits for a window with variable refresh.
    PointerWaits,
    /// Not shown; try again one refresh later.
    Again,
    /// Could not be shown, and trying again did not help.
    Failed,
}

impl Backend {
    pub fn renderer(&mut self) -> Option<&mut GlesRenderer> {
        match self {
            Backend::Busy => None,
            Backend::Headless(b) => Some(&mut b.renderer),
            Backend::Winit(b) => Some(b.renderer()),
            Backend::Tty(b) => Some(&mut b.renderer),
        }
    }

    pub fn render_node(&self) -> Option<DrmNode> {
        match self {
            Backend::Tty(b) => Some(b.render_node),
            Backend::Winit(b) => b.render_node,
            _ => None,
        }
    }

    pub fn syncobj(&mut self) -> Option<&mut DrmSyncobjState> {
        match self {
            Backend::Tty(b) => b.syncobj.as_mut(),
            _ => None,
        }
    }

    pub fn feedback(&self, output: &str) -> Option<Feedback> {
        match self {
            Backend::Tty(b) => b.feedback(output),
            _ => None,
        }
    }

    pub fn submit(
        &mut self,
        o: &OutputState,
        elements: &[Element],
        clear: [f32; 4],
        direct: bool,
        time: Time<Monotonic>,
        in_flight: impl FnOnce(&RenderElementStates) -> InFlight,
    ) -> Option<(Submitted, RenderElementStates)> {
        let (submitted, states) = match self {
            Backend::Busy => return None,
            Backend::Tty(b) => return b.submit(o, elements, clear, direct, in_flight),
            Backend::Headless(b) => return b.submit(o, elements, clear, in_flight),
            Backend::Winit(b) => b.submit(o, elements, clear)?,
        };
        if submitted == Submitted::Shown {
            let refresh = Refresh::fixed(o.refresh_interval());
            in_flight(&states)
                .feedback
                .presented::<_, Monotonic>(time, refresh, 0, Kind::empty());
        }
        Some((submitted, states))
    }

    /// False while another virtual terminal is in front.
    pub fn is_active(&self) -> bool {
        match self {
            Backend::Tty(b) => b.active,
            _ => true,
        }
    }
    /// Frames are on the screen when `frame_shown` says so, not before.
    pub fn has_vblanks(&self) -> bool {
        matches!(self, Backend::Tty(_) | Backend::Headless(_))
    }
    pub fn is_headless(&self) -> bool {
        matches!(self, Backend::Headless(_))
    }
    /// Not a window or a test: this is the user's desktop.
    pub fn is_real_session(&self) -> bool {
        matches!(self, Backend::Tty(_))
    }
    /// EGL window surfaces have their origin at the bottom.
    pub fn upside_down(&self) -> bool {
        matches!(self, Backend::Winit(_))
    }

    pub fn set_vrr(&mut self, output: &str, on: bool) {
        if let Backend::Tty(b) = self {
            b.set_vrr(output, on);
        }
    }
    pub fn vrr(&self, output: &str) -> bool {
        matches!(self, Backend::Tty(b) if b.vrr(output))
    }
    pub fn set_displays(&mut self, on: bool) {
        if let Backend::Tty(b) = self
            && !on
        {
            b.displays_off();
        }
    }
    pub fn set_leds(&mut self, leds: LedState) {
        if let Backend::Tty(b) = self {
            b.set_leds(leds);
        }
    }
    pub fn configure_input(&mut self, input: &Input) {
        if let Backend::Tty(b) = self {
            b.configure_input(input);
        }
    }
    pub fn change_vt(&mut self, vt: i32) {
        if let Backend::Tty(b) = self {
            b.change_vt(vt);
        }
    }
}

/// When and how the display took a frame.
pub struct Shown {
    pub time: Time<Monotonic>,
    /// From the display itself, not from when we heard of it.
    pub exact: bool,
    /// The display takes frames when they come, not at fixed moments.
    pub variable: bool,
    pub sequence: u64,
}

impl Aerolith {
    /// The display took the last frame and is ready for the next one.
    fn frame_shown(&mut self, i: usize, frame: Option<InFlight>, shown: Shown) {
        let interval = self.outputs[i].refresh_interval();
        if let Some(mut frame) = frame {
            let refresh = if shown.variable {
                Refresh::variable(interval)
            } else {
                Refresh::fixed(interval)
            };
            let mut flags = Kind::Vsync;
            if shown.exact {
                flags |= Kind::HwClock | Kind::HwCompletion;
            }
            frame
                .feedback
                .presented::<_, Monotonic>(shown.time, refresh, shown.sequence, flags);
            if frame.locked {
                self.outputs[i].locked_frame = true;
            }
        }
        let regular = shown.exact && !shown.variable && self.pacing;
        let time = regular.then(|| shown.time.into());
        let late = self.outputs[i].pacer.shown(time, interval);
        self.stats.frames_late += late as u64;
        self.check_locked_frames();
        self.refresh_passed(i);
    }
}

/// Connects a new state with its backend: formats, outputs, events.
pub fn start(state: &mut Aerolith) -> Result<(), Box<dyn std::error::Error>> {
    let node = state.backend.render_node();
    let dh = state.dh.clone();
    let renderer = state.backend.renderer().ok_or("no renderer")?;
    state.proto.shm.update_formats(renderer.shm_formats());
    if let Some(node) = node {
        if let Err(err) = renderer.bind_wl_display(&dh) {
            info!("no wl_drm for old clients: {err}");
        }
        let formats = renderer.dmabuf_formats();
        let feedback = DmabufFeedbackBuilder::new(node.dev_id(), formats).build()?;
        state
            .proto
            .dmabuf
            .create_global_with_default_feedback::<Aerolith>(&dh, &feedback);
    }
    match &mut state.backend {
        Backend::Headless(b) => {
            for output in b.outputs() {
                state.add_output(output);
            }
        }
        Backend::Winit(b) => {
            let output = b.output();
            state.add_output(output);
        }
        Backend::Tty(_) => {
            let input = state.config.input.clone();
            state.backend.configure_input(&input);
            tty::start(state)?;
        }
        Backend::Busy => {}
    }
    if state.outputs.is_empty() {
        warn!("no display is connected; waiting for one");
    }
    Ok(())
}

/// Modes, and outputs that were switched on or off in the config.
pub fn reconfigure_outputs(state: &mut Aerolith) {
    if matches!(state.backend, Backend::Tty(_)) {
        tty::reconfigure(state);
    }
}

/// 10 bit first: gradients of the dark theme band visibly with 8.
pub const COLOR_FORMATS: [Fourcc; 4] = [
    Fourcc::Xrgb2101010,
    Fourcc::Xbgr2101010,
    Fourcc::Argb8888,
    Fourcc::Abgr8888,
];

fn new_output(name: &str, size_mm: (i32, i32), make: &str, model: &str, serial: &str) -> Output {
    Output::new(
        name.to_string(),
        smithay::output::PhysicalProperties {
            size: size_mm.into(),
            subpixel: smithay::output::Subpixel::Unknown,
            make: make.into(),
            model: model.into(),
            serial_number: serial.into(),
        },
    )
}
