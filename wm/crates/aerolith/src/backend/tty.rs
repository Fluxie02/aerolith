//! The real thing: a GPU, its connectors, and the input devices of the seat.
//!
//! One GPU drives everything: the one the monitors are connected to. A frame
//! never crosses to another card, which is what makes multi-GPU setups slow.
//!
//! A fullscreen window that covers its output goes to the primary plane as it
//! is (direct scanout), the pointer to the cursor plane. Then the GPU does no
//! work for the desktop at all.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aerolith_config::{AccelProfile, Input, Vrr};
use smithay::backend::allocator::Modifier;
use smithay::backend::allocator::format::FormatSet;
use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::drm::compositor::{FrameError, FrameFlags, PrimaryPlaneElement};
use smithay::backend::drm::exporter::gbm::GbmFramebufferExporter;
use smithay::backend::drm::output::{DrmOutput, DrmOutputManager, DrmOutputRenderElements};
use smithay::backend::drm::{
    DrmDevice, DrmDeviceFd, DrmError, DrmEvent, DrmEventMetadata, DrmEventTime, DrmNode, NodeType, VrrSupport,
};
use smithay::backend::egl::context::ContextPriority;
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::ImportDma;
use smithay::backend::renderer::element::RenderElementStates;
use smithay::backend::renderer::gles::GlesRenderer;
use smithay::backend::session::libseat::{LibSeatSession, LibSeatSessionNotifier};
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{UdevBackend, UdevEvent, all_gpus, primary_gpu};
use smithay::input::keyboard::LedState;
use smithay::output::Mode as OutputMode;
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::{LoopHandle, RegistrationToken};
use smithay::reexports::drm::Device as BasicDevice;
use smithay::reexports::drm::control::{Device as ControlDevice, ModeTypeFlags, connector, crtc};
use smithay::reexports::input::{self as libinput, DeviceCapability, Libinput};
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_protocols::wp::linux_dmabuf::zv1::server::zwp_linux_dmabuf_feedback_v1::TrancheFlags;
use smithay::reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind;
use smithay::utils::{DeviceFd, Monotonic, Time};
use smithay::wayland::dmabuf::DmabufFeedbackBuilder;
use smithay::wayland::drm_syncobj::{DrmSyncobjState, supports_syncobj_eventfd};
use smithay::wayland::presentation::Refresh;
use smithay_drm_extras::display_info;
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};
use tracing::{debug, error, info, warn};

use super::{Backend, COLOR_FORMATS, InFlight, Submitted};
use crate::render::{Element, Feedback};
use crate::state::{Aerolith, OutputState, Redraw};

type Allocator = GbmAllocator<DrmDeviceFd>;
type Exporter = GbmFramebufferExporter<DrmDeviceFd>;
type Presented = Option<InFlight>;
type Manager = DrmOutputManager<Allocator, Exporter, Presented, DrmDeviceFd>;
type Drm = DrmOutput<Allocator, Exporter, Presented, DrmDeviceFd>;
type NoElements = DrmOutputRenderElements<GlesRenderer, Element>;

/// While a game with variable refresh draws, the pointer waits for its frames
/// instead of forcing extra ones. If it draws less often than this, it does not.
const CURSOR_WAITS: Duration = Duration::from_millis(40);

pub struct Tty {
    pub renderer: GlesRenderer,
    pub render_node: DrmNode,
    pub syncobj: Option<DrmSyncobjState>,
    pub active: bool,
    node: DrmNode,
    session: LibSeatSession,
    manager: Manager,
    scanner: DrmScanner,
    surfaces: HashMap<crtc::Handle, Surface>,
    nvidia: bool,
    libinput: Libinput,
    devices: Vec<libinput::Device>,
    input: Option<Input>,
    /// Waiting to be connected to the state.
    sources: Option<(LibSeatSessionNotifier, UdevBackend)>,
}

struct Surface {
    name: String,
    connector: connector::Info,
    drm: Drm,
    feedback: Option<Feedback>,
    vrr: bool,
    /// Last frame that showed something new, apart from the pointer.
    last_frame: Option<Instant>,
    last_vblank: Option<Time<Monotonic>>,
    throttle: Option<RegistrationToken>,
    failures: u32,
}

fn has_monitor(fd: &DrmDeviceFd) -> bool {
    let Ok(resources) = fd.resource_handles() else {
        return false;
    };
    resources
        .connectors()
        .iter()
        .filter_map(|c| fd.get_connector(*c, false).ok())
        .any(|c| c.state() == connector::State::Connected)
}

/// The GPU with a monitor on it, the boot GPU first.
fn choose_gpu(
    session: &mut LibSeatSession,
) -> Result<(PathBuf, DrmDeviceFd), Box<dyn std::error::Error>> {
    let mut open = |path: &Path| -> Option<DrmDeviceFd> {
        let flags = OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK;
        match session.open(path, flags) {
            Ok(fd) => Some(DrmDeviceFd::new(DeviceFd::from(fd))),
            Err(err) => {
                warn!(?path, "cannot open GPU: {err}");
                None
            }
        }
    };
    if let Some(path) = std::env::var_os("AEROLITH_GPU").map(PathBuf::from) {
        let fd = open(&path).ok_or("AEROLITH_GPU cannot be opened")?;
        return Ok((path, fd));
    }
    let seat = "seat0";
    let mut paths: Vec<PathBuf> = primary_gpu(seat)?.into_iter().collect();
    for path in all_gpus(seat)? {
        if !paths.contains(&path) {
            paths.push(path);
        }
    }
    let mut first = None;
    for path in paths {
        let Some(fd) = open(&path) else { continue };
        if has_monitor(&fd) {
            return Ok((path, fd));
        }
        first.get_or_insert((path, fd));
    }
    first.ok_or_else(|| "no GPU found; is your user allowed to use this seat?".into())
}

impl Tty {
    pub fn new(handle: &LoopHandle<'static, Aerolith>) -> Result<Self, Box<dyn std::error::Error>> {
        let (mut session, session_events) = LibSeatSession::new().map_err(|err| {
            format!("no seat ({err}). Start AEROLITH from a login on a virtual terminal.")
        })?;
        let seat = session.seat();
        let udev = UdevBackend::new(&seat)?;
        let (path, fd) = choose_gpu(&mut session)?;
        info!(?path, "GPU");
        let node = DrmNode::from_path(&path)?;

        let (drm, drm_events) = DrmDevice::new(fd.clone(), true)?;
        let nvidia = drm.get_driver().is_ok_and(|d| {
            let text = format!("{:?} {:?}", d.name(), d.description()).to_lowercase();
            text.contains("nvidia")
        });
        let gbm = GbmDevice::new(fd)?;
        // SAFETY: the GBM device outlives the display, which holds a clone.
        let display = unsafe { EGLDisplay::new(gbm.clone())? };
        let device = EGLDevice::device_for_display(&display)?;
        let render_node = device
            .try_get_render_node()
            .ok()
            .flatten()
            .or_else(|| node.node_with_type(NodeType::Render)?.ok())
            .unwrap_or(node);
        let context = EGLContext::new_with_priority(&display, ContextPriority::High)?;
        // SAFETY: the context is only used on this thread.
        let renderer = unsafe { GlesRenderer::new(context)? };

        let allocator = GbmAllocator::new(
            gbm.clone(),
            GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT,
        );
        let exporter = GbmFramebufferExporter::new(gbm.clone(), Some(render_node).into());
        let formats = renderer.egl_context().dmabuf_render_formats().clone();
        let manager = DrmOutputManager::new(
            drm,
            allocator,
            exporter,
            Some(gbm),
            COLOR_FORMATS,
            formats.iter().copied().collect::<Vec<_>>(),
        );

        handle.insert_source(drm_events, |event, metadata, state| match event {
            DrmEvent::VBlank(crtc) => state.vblank(crtc, metadata.take()),
            DrmEvent::Error(err) => error!("display: {err}"),
        })?;

        let mut context = Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(
            session.clone().into(),
        );
        context
            .udev_assign_seat(&seat)
            .map_err(|()| "libinput refused the seat")?;
        handle.insert_source(
            LibinputInputBackend::new(context.clone()),
            |event, _, state| match event {
                InputEvent::DeviceAdded { device } => state.device_added(device),
                InputEvent::DeviceRemoved { device } => {
                    if let Backend::Tty(b) = &mut state.backend {
                        b.devices.retain(|d| *d != device);
                    }
                }
                event => state.process_input(event),
            },
        )?;

        Ok(Tty {
            renderer,
            render_node,
            syncobj: None,
            active: true,
            node,
            session,
            manager,
            scanner: DrmScanner::new(),
            surfaces: HashMap::new(),
            nvidia,
            libinput: context,
            devices: Vec::new(),
            input: None,
            sources: Some((session_events, udev)),
        })
    }

    fn surface(&self, output: &str) -> Option<&Surface> {
        self.surfaces.values().find(|s| s.name == output)
    }
    fn surface_mut(&mut self, output: &str) -> Option<&mut Surface> {
        self.surfaces.values_mut().find(|s| s.name == output)
    }

    pub fn feedback(&self, output: &str) -> Option<Feedback> {
        self.surface(output)?.feedback.clone()
    }

    pub fn vrr(&self, output: &str) -> bool {
        self.surface(output).is_some_and(|s| s.vrr)
    }

    pub fn set_vrr(&mut self, output: &str, on: bool) {
        let Some(s) = self.surface_mut(output) else {
            return;
        };
        if s.vrr == on {
            return;
        }
        let connector = s.connector.handle();
        let result = s.drm.with_compositor(|c| {
            if on
                && matches!(
                    c.vrr_supported(connector),
                    Ok(VrrSupport::NotSupported) | Err(_)
                )
            {
                return Ok(false);
            }
            c.use_vrr(on).map(|()| on)
        });
        match result {
            Ok(now) => {
                if s.vrr != now {
                    info!(output, on = now, "variable refresh rate");
                }
                s.vrr = now;
            }
            Err(err) => warn!(output, "variable refresh rate: {err}"),
        }
    }

    pub fn displays_off(&mut self) {
        for s in self.surfaces.values_mut() {
            if let Err(err) = s.drm.with_compositor(|c| c.clear()) {
                warn!(output = s.name, "display off: {err}");
            }
        }
    }

    pub fn change_vt(&mut self, vt: i32) {
        if let Err(err) = self.session.change_vt(vt) {
            warn!(vt, "virtual terminal: {err}");
        }
    }

    pub fn set_leds(&mut self, leds: LedState) {
        for device in self
            .devices
            .iter_mut()
            .filter(|d| d.has_capability(DeviceCapability::Keyboard))
        {
            device.led_update(leds.into());
        }
    }

    pub fn configure_input(&mut self, input: &Input) {
        self.input = Some(input.clone());
        for device in &mut self.devices {
            configure_device(device, input);
        }
    }

    pub fn submit(
        &mut self,
        o: &OutputState,
        elements: &[Element],
        clear: [f32; 4],
        direct: bool,
        in_flight: impl FnOnce(&RenderElementStates) -> InFlight,
    ) -> Option<(Submitted, RenderElementStates)> {
        if !self.active {
            return None;
        }
        let s = self.surfaces.values_mut().find(|s| s.name == o.name)?;
        let mut flags = FrameFlags::ALLOW_CURSOR_PLANE_SCANOUT;
        if direct && o.fullscreen.is_some() {
            flags |= FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT
                | FrameFlags::ALLOW_PRIMARY_PLANE_SCANOUT_ANY;
        }
        let cursor_waits = s.vrr && s.last_frame.is_some_and(|t| t.elapsed() < CURSOR_WAITS);
        if cursor_waits {
            flags |= FrameFlags::SKIP_CURSOR_ONLY_UPDATES;
        }
        let (empty, states, scanned_out) =
            match s
                .drm
                .render_frame(&mut self.renderer, elements, clear, flags)
            {
                Ok(frame) => {
                    let mut scanned_out = true;
                    if let PrimaryPlaneElement::Swapchain(element) = &frame.primary_element {
                        scanned_out = false;
                        // The display engine waits for the GPU itself if it can.
                        if frame.needs_sync()
                            && let Err(err) = element.sync.wait()
                        {
                            warn!("waiting for the GPU: {err}");
                        }
                    }
                    (frame.is_empty, frame.states, scanned_out)
                }
                Err(err) => {
                    warn!(output = s.name, "drawing failed: {err}");
                    return s.failed(RenderElementStates::default());
                }
            };
        if empty {
            let result = if cursor_waits {
                Submitted::Again
            } else {
                Submitted::Unchanged
            };
            return Some((result, states));
        }
        match s.drm.queue_frame(Some(in_flight(&states))) {
            Ok(()) => {
                s.failures = 0;
                s.last_frame = Some(Instant::now());
                Some((Submitted::Queued { scanned_out }, states))
            }
            Err(FrameError::EmptyFrame) => Some((Submitted::Unchanged, states)),
            Err(FrameError::DrmError(DrmError::DeviceInactive)) => None,
            Err(err) => {
                warn!(output = s.name, "the display refused a frame: {err}");
                if let Err(err) = s.drm.with_compositor(|c| c.reset_state()) {
                    warn!(output = s.name, "reset: {err}");
                }
                s.failed(states)
            }
        }
    }

    fn formats_feedback(&self, drm: &Drm) -> Option<Feedback> {
        let render: FormatSet = self.renderer.dmabuf_formats();
        // Only formats we can also draw from: a window is not always scanned out.
        let scanout: FormatSet = drm.with_compositor(|c| {
            c.surface()
                .plane_info()
                .formats
                .iter()
                .copied()
                .filter(|f| render.contains(f))
                .collect()
        });
        // Linear is slow to render to on most GPUs and is offered anyway.
        let scanout: FormatSet = scanout
            .into_iter()
            .filter(|f| f.modifier != Modifier::Linear)
            .collect();
        let builder = DmabufFeedbackBuilder::new(self.render_node.dev_id(), render);
        let plain = builder.clone().build().ok()?;
        let direct = builder
            .add_preference_tranche(self.node.dev_id(), TrancheFlags::Scanout, scanout, 4u32..=6)
            .build()
            .ok()?;
        Some(Feedback {
            render: plain,
            scanout: direct,
        })
    }
}

impl Surface {
    /// A few tries, then wait until something changes.
    fn failed(&mut self, states: RenderElementStates) -> Option<(Submitted, RenderElementStates)> {
        self.failures += 1;
        let again = !self.failures.is_multiple_of(10);
        Some((
            if again {
                Submitted::Again
            } else {
                Submitted::Failed
            },
            states,
        ))
    }
}

fn configure_device(device: &mut libinput::Device, input: &Input) {
    let ignore = |_: libinput::DeviceConfigError| ();
    let touchpad = device.config_tap_finger_count() > 0;
    if touchpad {
        let _ = device
            .config_tap_set_enabled(input.touchpad_tap)
            .map_err(ignore);
        if device.config_dwt_is_available() {
            let _ = device
                .config_dwt_set_enabled(input.touchpad_disable_while_typing)
                .map_err(ignore);
        }
    }
    if device.config_scroll_has_natural_scroll() {
        let natural = if touchpad {
            input.touchpad_natural_scroll
        } else {
            input.natural_scroll
        };
        let _ = device
            .config_scroll_set_natural_scroll_enabled(natural)
            .map_err(ignore);
    }
    if device.config_accel_is_available() {
        let _ = device
            .config_accel_set_speed(input.pointer_speed.clamp(-1.0, 1.0))
            .map_err(ignore);
        let profile = match input.accel_profile {
            Some(AccelProfile::Flat) => Some(libinput::AccelProfile::Flat),
            Some(AccelProfile::Adaptive) => Some(libinput::AccelProfile::Adaptive),
            None => device.config_accel_default_profile(),
        };
        if let Some(profile) = profile {
            let _ = device.config_accel_set_profile(profile).map_err(ignore);
        }
    }
}

/// Everything that needs the state: explicit sync, outputs, hotplug, VT switches.
pub fn start(state: &mut Aerolith) -> Result<(), Box<dyn std::error::Error>> {
    let dh = state.dh.clone();
    let Backend::Tty(b) = &mut state.backend else {
        return Ok(());
    };
    let fd = b.manager.device().device_fd().clone();
    if supports_syncobj_eventfd(&fd) {
        b.syncobj = Some(DrmSyncobjState::new::<Aerolith>(&dh, fd));
    } else {
        info!("the kernel has no explicit sync; using implicit fences");
    }
    let sources = b.sources.take();
    if let Some((session, udev)) = sources {
        state
            .handle
            .insert_source(session, |event, _, state| match event {
                SessionEvent::PauseSession => state.session_paused(),
                SessionEvent::ActivateSession => state.session_resumed(),
            })?;
        state.handle.insert_source(udev, |event, _, state| {
            if let UdevEvent::Changed { device_id } = event
                && matches!(&state.backend, Backend::Tty(b) if b.active && b.node.dev_id() == device_id)
            {
                state.scan_connectors();
            }
        })?;
    }
    state.scan_connectors();
    Ok(())
}

pub fn reconfigure(state: &mut Aerolith) {
    let Backend::Tty(b) = &state.backend else {
        return;
    };
    let connected: Vec<(connector::Info, crtc::Handle)> = b
        .scanner
        .crtcs()
        .map(|(info, crtc)| (info.clone(), crtc))
        .collect();
    for (connector, crtc) in connected {
        let Backend::Tty(b) = &mut state.backend else {
            return;
        };
        let Some(s) = b.surfaces.get_mut(&crtc) else {
            state.connect(connector, crtc);
            continue;
        };
        let name = s.name.clone();
        let Some(i) = state.output_index(&name) else {
            continue;
        };
        let output = state.outputs[i].output.clone();
        let config = state.output_config(&output);
        if !config.enabled {
            state.disconnect(crtc);
            continue;
        }
        let Some(mode) = choose_mode(&connector, &config) else {
            continue;
        };
        let wl_mode = OutputMode::from(mode);
        if output.current_mode() == Some(wl_mode) {
            continue;
        }
        let Backend::Tty(b) = &mut state.backend else {
            return;
        };
        let Some(s) = b.surfaces.get_mut(&crtc) else {
            continue;
        };
        match s
            .drm
            .use_mode(mode, &mut b.renderer, &NoElements::default())
        {
            Ok(()) => output.change_current_state(Some(wl_mode), None, None, None),
            Err(err) => {
                state.tell_user(
                    "The display mode was not changed",
                    &format!("{name} refused it: {err}"),
                );
            }
        }
    }
    state.update_capture_constraints();
}

fn choose_mode(
    connector: &connector::Info,
    config: &aerolith_config::Output,
) -> Option<smithay::reexports::drm::control::Mode> {
    let modes = connector.modes();
    if let Some((w, h, hz)) = config.mode {
        let fits = modes.iter().filter(|m| m.size() == (w, h));
        let best = match hz {
            Some(hz) => fits.min_by_key(|m| (m.vrefresh() as i64 - hz as i64).abs()),
            None => fits.max_by_key(|m| m.vrefresh()),
        };
        if best.is_some() {
            return best.copied();
        }
        warn!(w, h, "the display does not have the configured mode");
    }
    // The preferred resolution, at the highest rate the monitor offers for it:
    // many 144 Hz monitors call their 60 Hz mode the preferred one.
    let preferred = modes
        .iter()
        .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
        .or(modes.first())?;
    modes
        .iter()
        .filter(|m| m.size() == preferred.size())
        .max_by_key(|m| m.vrefresh())
        .copied()
}

impl Aerolith {
    fn device_added(&mut self, mut device: libinput::Device) {
        let leds = self.keyboard.led_state();
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        if let Some(input) = &b.input {
            configure_device(&mut device, input);
        }
        if device.has_capability(DeviceCapability::Keyboard) {
            device.led_update(leds.into());
        }
        debug!(name = %device.name(), "input device");
        b.devices.push(device);
    }

    fn session_paused(&mut self) {
        info!("another virtual terminal is in front");
        if let Backend::Tty(b) = &mut self.backend {
            b.active = false;
            b.libinput.suspend();
            b.manager.pause();
        }
        self.release_all_keys();
        self.check_locked_frames();
    }

    fn session_resumed(&mut self) {
        info!("in front again");
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        if b.libinput.resume().is_err() {
            error!("input devices did not come back");
        }
        if let Err(err) = b.manager.lock().activate(false) {
            error!("the display did not come back: {err}");
        }
        b.active = true;
        for s in b.surfaces.values_mut() {
            s.failures = 0;
            s.last_vblank = None;
        }
        // Monitors may have been swapped in the meantime.
        self.scan_connectors();
        self.redraw_from_scratch();
        self.activity();
        self.clock_tick();
    }

    /// Forgets frames that were on their way; their vblank may never come.
    pub fn redraw_from_scratch(&mut self) {
        for o in &mut self.outputs {
            if let Redraw::WaitingForTimer { token, .. } =
                std::mem::replace(&mut o.redraw, Redraw::Queued)
            {
                self.handle.remove(token);
            }
        }
    }

    fn scan_connectors(&mut self) {
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        let result = match b.scanner.scan_connectors(b.manager.device()) {
            Ok(r) => r,
            Err(err) => return warn!("cannot read the connectors: {err}"),
        };
        for event in result.iter() {
            match event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                } => self.connect(connector, crtc),
                DrmScanEvent::Disconnected {
                    crtc: Some(crtc), ..
                } => self.disconnect(crtc),
                DrmScanEvent::Changed {
                    connector,
                    crtc: Some(crtc),
                } => {
                    self.disconnect(crtc);
                    self.connect(connector, crtc);
                }
                DrmScanEvent::Connected {
                    connector,
                    crtc: None,
                } => {
                    warn!(?connector, "this GPU cannot drive another display");
                }
                _ => {}
            }
        }
    }

    fn connect(&mut self, connector: connector::Info, crtc: crtc::Handle) {
        let name = format!(
            "{}-{}",
            connector.interface().as_str(),
            connector.interface_id()
        );
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        let device = b.manager.device();
        if is_headset(device, &connector) {
            info!(name, "not a desktop display");
            return;
        }
        let display = display_info::for_connector(device, connector.handle());
        let text = |v: Option<String>| v.unwrap_or_else(|| "Unknown".into());
        let mm = connector.size().unwrap_or((0, 0));
        let output = super::new_output(
            &name,
            (mm.0 as i32, mm.1 as i32),
            &text(display.as_ref().and_then(|d| d.make())),
            &text(display.as_ref().and_then(|d| d.model())),
            &text(display.as_ref().and_then(|d| d.serial())),
        );
        let config = self.output_config(&output);
        if !config.enabled {
            info!(name, "switched off in the config");
            return;
        }
        let Some(mode) = choose_mode(&connector, &config) else {
            return warn!(name, "the display offers no modes");
        };
        for m in connector.modes() {
            output.add_mode(OutputMode::from(*m));
        }
        let wl_mode = OutputMode::from(mode);
        output.set_preferred(wl_mode);
        output.change_current_state(Some(wl_mode), None, None, None);

        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        let mut planes = match b.manager.device().planes(&crtc) {
            Ok(p) => p,
            Err(err) => return warn!(name, "display planes: {err}"),
        };
        // Broken with the NVIDIA driver, and of no use to us elsewhere.
        planes.overlay.clear();
        let made = b.manager.lock().initialize_output(
            crtc,
            mode,
            &[connector.handle()],
            &output,
            Some(planes),
            &mut b.renderer,
            &NoElements::default(),
        );
        let drm: Drm = match made {
            Ok(d) => d,
            Err(err) => {
                return self.tell_user("A display could not be started", &format!("{name}: {err}"));
            }
        };
        info!(
            name,
            ?mm,
            width = mode.size().0,
            height = mode.size().1,
            hz = mode.vrefresh(),
            nvidia = b.nvidia
        );
        let feedback = b.formats_feedback(&drm);
        b.surfaces.insert(
            crtc,
            Surface {
                name: name.clone(),
                connector,
                drm,
                feedback,
                vrr: false,
                last_frame: None,
                last_vblank: None,
                throttle: None,
                failures: 0,
            },
        );
        self.add_output(output);
        self.backend.set_vrr(&name, config.vrr == Vrr::On);
    }

    fn disconnect(&mut self, crtc: crtc::Handle) {
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        let Some(s) = b.surfaces.remove(&crtc) else {
            return;
        };
        if let Some(token) = s.throttle {
            self.handle.remove(token);
        }
        let name = s.name.clone();
        drop(s);
        let restored = b
            .manager
            .lock()
            .try_to_restore_modifiers(&mut b.renderer, &NoElements::default());
        if let Err(err) = restored {
            debug!("modifiers: {err}");
        }
        self.remove_output(&name);
    }

    fn vblank(&mut self, crtc: crtc::Handle, metadata: Option<DrmEventMetadata>) {
        let now = self.clock.now();
        let Backend::Tty(b) = &mut self.backend else {
            return;
        };
        let Some(s) = b.surfaces.get_mut(&crtc) else {
            return;
        };
        if let Some(token) = s.throttle.take() {
            self.handle.remove(token);
        }
        let name = s.name.clone();
        let Some(i) = self.outputs.iter().position(|o| o.name == name) else {
            return;
        };
        let interval = self.outputs[i].refresh_interval();
        let (time, exact) = match metadata.as_ref().map(|m| &m.time) {
            Some(DrmEventTime::Monotonic(t)) if !t.is_zero() => (Time::<Monotonic>::from(*t), true),
            _ => (now, false),
        };

        // Some drivers report a flip long before the display is ready for the
        // next one; without this we would draw as fast as the GPU can.
        if let Some(last) = s.last_vblank {
            let left = interval.saturating_sub(Time::elapsed(&last, time));
            if left > interval / 2 {
                let sequence = metadata.as_ref().map_or(0, |m| m.sequence);
                let later = Duration::from(time) + left;
                let token =
                    self.handle
                        .insert_source(Timer::from_duration(left), move |_, _, state| {
                            let metadata = DrmEventMetadata {
                                sequence,
                                time: DrmEventTime::Monotonic(later),
                            };
                            state.vblank(crtc, Some(metadata));
                            TimeoutAction::Drop
                        });
                s.throttle = token.ok();
                return;
            }
        }
        s.last_vblank = Some(time);

        match s.drm.frame_submitted() {
            Ok(Some(Some(mut frame))) => {
                let refresh = if s.vrr {
                    Refresh::variable(interval)
                } else {
                    Refresh::fixed(interval)
                };
                let mut flags = Kind::Vsync;
                if exact {
                    flags |= Kind::HwClock | Kind::HwCompletion;
                }
                let sequence = metadata.as_ref().map_or(0, |m| m.sequence as u64);
                frame
                    .feedback
                    .presented::<_, Monotonic>(time, refresh, sequence, flags);
                if frame.locked {
                    self.outputs[i].locked_frame = true;
                }
            }
            Ok(_) => {}
            Err(err) => warn!(output = name, "after a frame: {err}"),
        }
        self.check_locked_frames();
        self.refresh_passed(i);
    }
}

/// VR headsets announce themselves as not being a desktop.
fn is_headset(device: &DrmDevice, connector: &connector::Info) -> bool {
    let Ok(properties) = device.get_properties(connector.handle()) else {
        return false;
    };
    properties.into_iter().any(|(handle, value)| {
        device.get_property(handle).is_ok_and(|info| {
            info.name().to_str() == Ok("non-desktop")
                && info.value_type().convert_value(value).as_boolean() == Some(true)
        })
    })
}
