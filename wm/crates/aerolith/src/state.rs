//! The compositor's state and the one place where layout meets windows.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aerolith_config::{Config, LayoutName, Motion, Vrr};
use aerolith_layout::{FullscreenKind, Layout, Placed};
use aerolith_types::{Rect, Stats, WindowId, WindowInfo};
use smithay::desktop::{PopupManager, Window, WindowSurfaceType, layer_map_for_output};
use smithay::input::keyboard::{KeyboardHandle, XkbConfig, repeat::KeyRepeat};
use smithay::input::pointer::{CursorImageStatus, PointerHandle};
use smithay::input::{Seat, SeatState};
use smithay::output::Output;
use smithay::reexports::calloop::generic::Generic;
use smithay::reexports::calloop::{
    Interest, LoopHandle, LoopSignal, Mode, PostAction, RegistrationToken,
};
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::backend::{
    ClientData, ClientId, DisconnectReason, GlobalId,
};
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{Display, DisplayHandle, Resource};
use smithay::utils::{
    Clock, IsAlive, Logical, Monotonic, Point, Rectangle, SERIAL_COUNTER, Size, Transform,
};
use smithay::wayland::compositor::{CompositorClientState, CompositorState, with_states};
use smithay::wayland::content_type::ContentTypeState;
use smithay::wayland::cursor_shape::CursorShapeManagerState;
use smithay::wayland::dmabuf::DmabufState;
use smithay::wayland::fifo::FifoManagerState;
use smithay::wayland::fixes::FixesState;
use smithay::wayland::foreign_toplevel_list::{ForeignToplevelHandle, ForeignToplevelListState};
use smithay::wayland::fractional_scale::{FractionalScaleManagerState, with_fractional_scale};
use smithay::wayland::idle_inhibit::IdleInhibitManagerState;
use smithay::wayland::idle_notify::IdleNotifierState;
use smithay::wayland::image_capture_source::{ImageCaptureSourceState, OutputCaptureSourceState};
use smithay::wayland::image_copy_capture::ImageCopyCaptureState;
use smithay::wayland::input_method::InputMethodManagerState;
use smithay::wayland::keyboard_shortcuts_inhibit::KeyboardShortcutsInhibitState;
use smithay::wayland::output::OutputManagerState;
use smithay::wayland::pointer_constraints::PointerConstraintsState;
use smithay::wayland::pointer_gestures::PointerGesturesState;
use smithay::wayland::presentation::PresentationState;
use smithay::wayland::relative_pointer::RelativePointerManagerState;
use smithay::wayland::security_context::{SecurityContext, SecurityContextState};
use smithay::wayland::selection::data_device::DataDeviceState;
use smithay::wayland::selection::ext_data_control::DataControlState as ExtDataControlState;
use smithay::wayland::selection::primary_selection::PrimarySelectionState;
use smithay::wayland::selection::wlr_data_control::DataControlState as WlrDataControlState;
use smithay::wayland::session_lock::SessionLockManagerState;
use smithay::wayland::shell::wlr_layer::{KeyboardInteractivity, Layer, WlrLayerShellState};
use smithay::wayland::shell::xdg::decoration::XdgDecorationState;
use smithay::wayland::shell::xdg::dialog::XdgDialogState;
use smithay::wayland::shell::xdg::{ToplevelSurface, XdgShellState, XdgToplevelSurfaceData};
use smithay::wayland::shm::ShmState;
use smithay::wayland::single_pixel_buffer::SinglePixelBufferState;
use smithay::wayland::socket::ListeningSocketSource;
use smithay::wayland::tablet_manager::TabletManagerState;
use smithay::wayland::text_input::TextInputManagerState;
use smithay::wayland::viewporter::ViewporterState;
use smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState;
use smithay::wayland::virtual_pointer::VirtualPointerManagerState;
use smithay::wayland::xdg_activation::XdgActivationState;
use smithay::wayland::xdg_foreign::XdgForeignState;
use tracing::{info, warn};

use crate::backend::Backend;
use crate::capture::CaptureSession;
use crate::cursor::Cursors;
use crate::input::Drag;
use crate::ipc::IpcServer;
use crate::lock::Lock;
use crate::pacing::Pacer;
use crate::shell_host::ShellHost;

/// How long a window takes to settle after a layout change.
pub const MOVE_MS: u64 = 160;
pub const FADE_MS: u64 = 120;

#[derive(Debug, Default)]
pub struct ClientState {
    pub compositor_state: CompositorClientState,
    pub security_context: Option<SecurityContext>,
}
impl ClientData for ClientState {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

pub struct Protocols {
    pub compositor: CompositorState,
    pub xdg_shell: XdgShellState,
    pub layer_shell: WlrLayerShellState,
    pub shm: ShmState,
    pub dmabuf: DmabufState,
    pub seat: SeatState<Aerolith>,
    pub data_device: DataDeviceState,
    pub primary_selection: PrimarySelectionState,
    pub wlr_data_control: WlrDataControlState,
    pub ext_data_control: ExtDataControlState,
    pub activation: XdgActivationState,
    pub shortcuts_inhibit: KeyboardShortcutsInhibitState,
    pub foreign: XdgForeignState,
    pub foreign_toplevels: ForeignToplevelListState,
    pub idle_notifier: IdleNotifierState<Aerolith>,
    pub session_lock: SessionLockManagerState,
    #[expect(dead_code, reason = "keeps the global alive")]
    pub capture_source: ImageCaptureSourceState,
    pub output_capture_source: OutputCaptureSourceState,
    pub image_copy: ImageCopyCaptureState,
}

pub struct Mapped {
    pub id: WindowId,
    pub window: Window,
    /// Where the layout wants it (global logical), without border.
    pub rect: Rect,
    pub placed: Option<Placed>,
    /// The name of the output it is on, while visible.
    pub output: Option<String>,
    /// Has a buffer. Until then it takes its place but is not drawn.
    pub mapped: bool,
    /// Fade-in start.
    pub opened: Option<Instant>,
    /// Slides from this offset to zero.
    pub slide: Option<(Point<f64, Logical>, Instant)>,
    /// Follows the pointer while a tiled window is dragged.
    pub drag_offset: Point<f64, Logical>,
    pub title: String,
    pub app_id: String,
    pub pid: Option<i32>,
    pub urgent: bool,
    pub handle: ForeignToplevelHandle,
    /// Last configure that was sent.
    pub configured: Option<smithay::utils::Serial>,
}

impl Mapped {
    pub fn surface(&self) -> &WlSurface {
        self.toplevel().wl_surface()
    }
    pub fn toplevel(&self) -> &ToplevelSurface {
        self.window
            .toplevel()
            .expect("only xdg toplevels are managed")
    }
    /// True once the client drew with the last size it was told.
    pub fn answered_last_configure(&self) -> bool {
        use smithay::wayland::shell::xdg::ToplevelCachedState;
        let acked = with_states(self.surface(), |states| {
            states
                .cached_state
                .get::<ToplevelCachedState>()
                .current()
                .last_acked
                .as_ref()
                .map(|c| c.serial)
        });
        match (self.configured, acked) {
            (Some(sent), Some(acked)) => acked.is_no_older_than(&sent),
            (None, _) => true,
            (_, None) => false,
        }
    }
    /// Offset from the final position at `now`, and whether it still moves.
    pub fn offset(&self, now: Instant) -> (Point<f64, Logical>, bool) {
        let mut offset = self.drag_offset;
        let mut moving = false;
        if let Some((from, start)) = self.slide {
            let t = now.saturating_duration_since(start).as_secs_f64() * 1000.0 / MOVE_MS as f64;
            if t < 1.0 {
                let left = (1.0 - t).powi(3);
                offset += Point::from((from.x * left, from.y * left));
                moving = true;
            }
        }
        (offset, moving)
    }
    pub fn alpha(&self, now: Instant) -> (f32, bool) {
        match self.opened {
            Some(start) => {
                let t =
                    now.saturating_duration_since(start).as_secs_f32() * 1000.0 / FADE_MS as f32;
                if t < 1.0 {
                    (t.max(0.05), true)
                } else {
                    (1.0, false)
                }
            }
            None => (1.0, false),
        }
    }
}

/// See `Aerolith::render_if_needed`.
#[derive(Debug, Default)]
pub enum Redraw {
    #[default]
    Idle,
    Queued,
    /// A frame is on its way to the screen.
    WaitingForVblank {
        again: bool,
    },
    /// Nothing changed and the refresh has to pass, or it is too early to draw.
    WaitingForTimer {
        token: RegistrationToken,
        again: bool,
        /// Only holds back the pointer: anything else is drawn at once.
        pointer: bool,
    },
}

pub struct OutputState {
    pub output: Output,
    pub name: String,
    pub config: aerolith_config::Output,
    pub global: Option<GlobalId>,
    pub redraw: Redraw,
    pub workspace: u32,
    /// Bottom to top, from the layout.
    pub windows: Vec<Placed>,
    pub fullscreen: Option<WindowId>,
    pub hatch_open: bool,
    /// No tiled window: the desktop is in view.
    pub ground_visible: bool,
    pub pacer: Pacer,
    pub colors: aerolith_shell::Colors,
    pub lock_surface: Option<smithay::wayland::session_lock::LockSurface>,
    /// This output shows a locked frame: on the screen, not on its way there.
    pub locked_frame: bool,
}

impl OutputState {
    pub fn rect(&self) -> Rect {
        let loc = self.output.current_location();
        let size = self.logical_size();
        Rect::new(loc.x, loc.y, size.w, size.h)
    }
    pub fn logical_size(&self) -> Size<i32, Logical> {
        let mode = self
            .output
            .current_mode()
            .map(|m| m.size)
            .unwrap_or_default();
        self.output
            .current_transform()
            .transform_size(mode)
            .to_f64()
            .to_logical(self.output.current_scale().fractional_scale())
            .to_i32_round()
    }
    pub fn scale(&self) -> f64 {
        self.output.current_scale().fractional_scale()
    }
    /// Over a fullscreen window only the overlay layer is drawn.
    pub fn shows_layer(&self, layer: Layer) -> bool {
        self.fullscreen.is_none() || layer == Layer::Overlay
    }
    pub fn refresh_interval(&self) -> Duration {
        let mhz = self
            .output
            .current_mode()
            .map(|m| m.refresh)
            .filter(|r| *r > 0)
            .unwrap_or(60_000);
        Duration::from_nanos(1_000_000_000_000 / mhz as u64)
    }
}

pub struct Aerolith {
    pub backend: Backend,
    pub dh: DisplayHandle,
    pub handle: LoopHandle<'static, Aerolith>,
    pub signal: LoopSignal,
    pub clock: Clock<Monotonic>,
    pub socket_name: String,

    pub config: Arc<Config>,
    pub config_path: PathBuf,

    pub layout: Layout,
    pub windows: HashMap<WindowId, Mapped>,
    /// Toplevels before their first commit.
    pub pending: Vec<Window>,
    pub next_id: WindowId,
    pub outputs: Vec<OutputState>,
    pub popups: PopupManager,
    /// The layout changed; applied before the next frame.
    pub layout_dirty: bool,

    pub proto: Protocols,
    pub seat: Seat<Aerolith>,
    pub keyboard: KeyboardHandle<Aerolith>,
    pub pointer: PointerHandle<Aerolith>,
    pub key_repeat: KeyRepeat<Aerolith>,
    pub input: crate::input::InputState,
    pub drag: Option<Drag>,
    pub cursor_status: CursorImageStatus,
    pub cursors: Cursors,
    pub dnd_icon: Option<(WlSurface, Point<i32, Logical>)>,
    pub layer_focus: Option<WlSurface>,
    /// Layer surfaces with a buffer.
    pub mapped_layers: Vec<WlSurface>,
    /// Menu that has the keyboard, and the surface it belongs to.
    pub popup_grab: Option<(WlSurface, smithay::desktop::PopupGrab<Self>)>,
    /// Our own copy: callbacks run while the seat is locked and must not ask it.
    pub pointer_pos: Point<f64, Logical>,
    /// Something moved; look again what is under the pointer.
    pub pointer_stale: bool,
    pub region: Option<crate::capture::Region>,

    pub blocks: crate::render::Blocks,
    pub hidden_timer: bool,
    pub session_started: bool,
    /// The config file changed; a reload is on its way.
    pub reload_waits: bool,
    pub shell: ShellHost,
    pub services: aerolith_services::Services,
    pub lock: Lock,
    pub idle: crate::idle::Idle,
    pub ipc: IpcServer,
    pub captures: Vec<CaptureSession>,
    pub xwayland: Option<crate::xwayland::Satellite>,
    pub stats: Stats,
    /// Draw as late as possible. Only ever off to measure the difference.
    pub pacing: bool,
}

pub fn layout_options(config: &Config) -> aerolith_layout::Options {
    let mut pinned = Vec::new();
    for (name, output) in &config.outputs {
        pinned.extend(output.workspaces.iter().map(|w| (*w, name.clone())));
    }
    aerolith_layout::Options {
        kind: match config.general.layout {
            LayoutName::Dwindle => aerolith_layout::LayoutKind::Dwindle,
            LayoutName::Master => aerolith_layout::LayoutKind::Master,
        },
        inner_gap: config.general.inner_gap,
        outer_gap: config.general.outer_gap,
        smart_gaps: config.general.smart_gaps,
        persistent: config.general.workspaces,
        pinned,
    }
}

pub fn xkb_config(input: &aerolith_config::Input) -> XkbConfig<'_> {
    XkbConfig {
        rules: "",
        model: &input.kb_model,
        layout: &input.kb_layout,
        variant: &input.kb_variant,
        options: (!input.kb_options.is_empty()).then(|| input.kb_options.clone()),
    }
}

impl Aerolith {
    pub fn new(
        display: Display<Aerolith>,
        handle: LoopHandle<'static, Aerolith>,
        signal: LoopSignal,
        backend: Backend,
        config_path: PathBuf,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let dh = display.handle();
        let clock = Clock::new();
        let (config, problems) = Config::load(&config_path);
        for p in &problems {
            warn!(line = ?p.line, "config: {}", p.message);
        }

        let source = ListeningSocketSource::new_auto()?;
        let socket_name = source.socket_name().to_string_lossy().into_owned();
        handle.insert_source(source, |stream, _, state| {
            if let Err(err) = state
                .dh
                .insert_client(stream, Arc::new(ClientState::default()))
            {
                warn!("could not accept a client: {err}");
            }
        })?;
        handle.insert_source(
            Generic::new(display, Interest::READ, Mode::Level),
            |_, display, state| {
                // SAFETY: the display is owned by this source and never dropped by the callback.
                if let Err(err) = unsafe { display.get_mut().dispatch_clients(state) } {
                    warn!("wayland dispatch: {err}");
                }
                Ok(PostAction::Continue)
            },
        )?;
        info!(socket = socket_name, "listening");

        let trusted = |client: &smithay::reexports::wayland_server::Client| {
            client
                .get_data::<ClientState>()
                .is_none_or(|c| c.security_context.is_none())
        };
        let primary_selection = PrimarySelectionState::new::<Self>(&dh);
        let mut seat_state = SeatState::new();
        let mut seat = seat_state.new_wl_seat(&dh, "seat0");
        let keyboard = match seat.add_keyboard(
            xkb_config(&config.input),
            config.input.repeat_delay,
            config.input.repeat_rate,
        ) {
            Ok(k) => k,
            Err(err) => {
                warn!("keyboard layout rejected, using the default: {err:?}");
                seat.add_keyboard(
                    XkbConfig::default(),
                    config.input.repeat_delay,
                    config.input.repeat_rate,
                )?
            }
        };
        keyboard.set_compositor_side_repeat(true);
        if config.input.numlock {
            let mut mods = keyboard.modifier_state();
            mods.num_lock = true;
            keyboard.set_modifier_state(mods);
        }
        let pointer = seat.add_pointer();

        let proto = Protocols {
            compositor: CompositorState::new_v6::<Self>(&dh),
            xdg_shell: XdgShellState::new_with_capabilities::<Self>(
                &dh,
                [
                    xdg_toplevel::WmCapabilities::Fullscreen,
                    xdg_toplevel::WmCapabilities::Maximize,
                ],
            ),
            layer_shell: WlrLayerShellState::new_with_filter::<Self, _>(&dh, trusted),
            shm: ShmState::new::<Self>(&dh, vec![]),
            dmabuf: DmabufState::new(),
            seat: seat_state,
            data_device: DataDeviceState::new::<Self>(&dh),
            wlr_data_control: WlrDataControlState::new::<Self, _>(
                &dh,
                Some(&primary_selection),
                trusted,
            ),
            ext_data_control: ExtDataControlState::new::<Self, _>(
                &dh,
                Some(&primary_selection),
                trusted,
            ),
            primary_selection,
            activation: XdgActivationState::new::<Self>(&dh),
            shortcuts_inhibit: KeyboardShortcutsInhibitState::new::<Self>(&dh),
            foreign: XdgForeignState::new::<Self>(&dh),
            foreign_toplevels: ForeignToplevelListState::new_with_filter::<Self>(&dh, trusted),
            idle_notifier: IdleNotifierState::new(&dh, handle.clone()),
            session_lock: SessionLockManagerState::new::<Self, _>(&dh, trusted),
            capture_source: ImageCaptureSourceState::new(),
            output_capture_source: OutputCaptureSourceState::new_with_filter::<Self, _>(
                &dh, trusted,
            ),
            image_copy: ImageCopyCaptureState::new_with_filter::<Self, _>(&dh, trusted),
        };
        // Globals without state of their own; they live as long as the display.
        OutputManagerState::new_with_xdg_output::<Self>(&dh);
        XdgDecorationState::new::<Self>(&dh);
        XdgDialogState::new::<Self>(&dh);
        ViewporterState::new::<Self>(&dh);
        FractionalScaleManagerState::new::<Self>(&dh);
        SinglePixelBufferState::new::<Self>(&dh);
        PresentationState::new::<Self>(&dh, clock.id() as u32);
        CursorShapeManagerState::new::<Self>(&dh);
        TabletManagerState::new::<Self>(&dh);
        TextInputManagerState::new::<Self>(&dh);
        InputMethodManagerState::new::<Self, _>(&dh, trusted);
        VirtualKeyboardManagerState::new::<Self, _>(&dh, trusted);
        VirtualPointerManagerState::new::<Self, _>(&dh, trusted);
        PointerConstraintsState::new::<Self>(&dh);
        PointerGesturesState::new::<Self>(&dh);
        RelativePointerManagerState::new::<Self>(&dh);
        IdleInhibitManagerState::new::<Self>(&dh);
        FifoManagerState::new::<Self>(&dh);
        ContentTypeState::new::<Self>(&dh);
        SecurityContextState::new::<Self, _>(&dh, trusted);
        FixesState::new::<Self>(&dh);

        let config = Arc::new(config);
        let shell = ShellHost::start(&handle, config.clone(), problems)?;
        let services = crate::shell_host::start_services(&handle, &config)?;
        let ipc = IpcServer::start(&handle, &socket_name)?;
        let cursors = Cursors::new(&config.input.cursor_theme, config.input.cursor_size);
        let idle = crate::idle::Idle::new(&handle);

        Ok(Aerolith {
            backend,
            key_repeat: KeyRepeat::new(handle.clone()),
            dh,
            handle,
            signal,
            clock,
            socket_name,
            layout: Layout::new(layout_options(&config)),
            config,
            config_path,
            windows: HashMap::new(),
            pending: Vec::new(),
            next_id: 1,
            outputs: Vec::new(),
            popups: PopupManager::default(),
            layout_dirty: false,
            proto,
            seat,
            keyboard,
            pointer,
            input: Default::default(),
            drag: None,
            cursor_status: CursorImageStatus::default_named(),
            cursors,
            dnd_icon: None,
            layer_focus: None,
            mapped_layers: Vec::new(),
            pointer_pos: Point::default(),
            popup_grab: None,
            pointer_stale: false,
            region: None,
            blocks: Default::default(),
            hidden_timer: false,
            session_started: false,
            reload_waits: false,
            shell,
            services,
            lock: Lock::default(),
            idle,
            ipc,
            captures: Vec::new(),
            xwayland: None,
            stats: Stats::default(),
            pacing: std::env::var_os("AEROLITH_PACING").is_none_or(|v| v != "off"),
        })
    }

    // ---- lookups -----------------------------------------------------------

    pub fn window_for(&self, surface: &WlSurface) -> Option<WindowId> {
        self.windows
            .values()
            .find(|w| w.surface() == surface)
            .map(|w| w.id)
    }

    pub fn output_index(&self, name: &str) -> Option<usize> {
        self.outputs.iter().position(|o| o.name == name)
    }

    pub fn output_at(&self, pos: Point<f64, Logical>) -> Option<usize> {
        self.outputs
            .iter()
            .position(|o| o.rect().contains(pos.x, pos.y))
    }

    pub fn focused_output(&self) -> Option<usize> {
        self.layout
            .focused_output()
            .and_then(|n| self.output_index(n))
    }

    // ---- outputs -----------------------------------------------------------

    pub fn output_config(&self, output: &Output) -> aerolith_config::Output {
        let p = output.physical_properties();
        let description = format!("{} {} {}", p.make, p.model, p.serial_number);
        self.config
            .outputs
            .get(&output.name())
            .or_else(|| {
                self.config
                    .outputs
                    .iter()
                    .find(|(k, _)| description.contains(k.as_str()))
                    .map(|(_, v)| v)
            })
            .cloned()
            .unwrap_or_default()
    }

    /// Takes an output whose mode is already set.
    pub fn add_output(&mut self, output: Output) {
        let config = self.output_config(&output);
        let name = output.name();
        let global = output.create_global::<Self>(&self.dh);
        info!(name, mode = ?output.current_mode(), "output added");
        self.outputs.push(OutputState {
            output,
            name: name.clone(),
            config,
            global: Some(global),
            redraw: Redraw::Idle,
            workspace: 1,
            windows: Vec::new(),
            fullscreen: None,
            hatch_open: false,
            ground_visible: true,
            pacer: Pacer::new(Duration::ZERO),
            colors: aerolith_shell::colors(&self.config, false),
            lock_surface: None,
            locked_frame: false,
        });
        self.place_outputs();
        let i = self.outputs.len() - 1;
        let (area, usable) = (self.outputs[i].rect(), self.usable_area(i));
        self.layout.add_output(&name, area, usable);
        if self.outputs.len() == 1 {
            let (x, y) = area.center();
            self.set_pointer_pos((x as f64, y as f64).into());
        }
        self.outputs_changed();
    }

    pub fn remove_output(&mut self, name: &str) {
        let Some(i) = self.output_index(name) else {
            return;
        };
        info!(name, "output removed");
        let state = self.outputs.remove(i);
        if let Redraw::WaitingForTimer { token, .. } = state.redraw {
            self.handle.remove(token);
        }
        for layer in layer_map_for_output(&state.output).layers() {
            layer.layer_surface().send_close();
        }
        state.output.leave_all();
        if let Some(global) = state.global {
            // Clients may still bind it for a moment; withdraw first, remove later.
            self.dh.disable_global::<Self>(global.clone());
            let timer =
                smithay::reexports::calloop::timer::Timer::from_duration(Duration::from_secs(10));
            let _ = self.handle.insert_source(timer, move |_, _, state| {
                state.dh.remove_global::<Self>(global.clone());
                smithay::reexports::calloop::timer::TimeoutAction::Drop
            });
        }
        self.captures.retain(|c| c.output != name);
        self.blocks.forget_output(name);
        self.shell.forget_output(name);
        self.layout.remove_output(name);
        self.place_outputs();
        self.outputs_changed();
        let pos = self.clamp_to_outputs(self.pointer_pos);
        self.set_pointer_pos(pos);
        // The lock may have waited for this output only.
        self.check_locked_frames();
    }

    /// Scale, rotation and position from the config. Called for all outputs at
    /// once because automatic positions depend on each other.
    pub fn place_outputs(&mut self) {
        let mut right = 0;
        for i in 0..self.outputs.len() {
            let config = self.output_config(&self.outputs[i].output);
            let o = &mut self.outputs[i];
            let scale = config.scale.unwrap_or_else(|| default_scale(&o.output));
            let transform = match (config.rotate, config.flipped) {
                (90, false) => Transform::_90,
                (180, false) => Transform::_180,
                (270, false) => Transform::_270,
                (90, true) => Transform::Flipped90,
                (180, true) => Transform::Flipped180,
                (270, true) => Transform::Flipped270,
                (_, true) => Transform::Flipped,
                _ => Transform::Normal,
            };
            let transform = if self.backend.upside_down() {
                Transform::Flipped180
            } else {
                transform
            };
            o.config = config;
            o.output.change_current_state(
                None,
                Some(transform),
                Some(smithay::output::Scale::Fractional(scale)),
                None,
            );
            let loc = o.config.position.unwrap_or((right, 0));
            o.output
                .change_current_state(None, None, None, Some(loc.into()));
            let rect = o.rect();
            right = right.max(rect.right());
            layer_map_for_output(&o.output).arrange();
        }
    }

    /// Output geometry or usable area changed: tell the layout and the clients.
    pub fn outputs_changed(&mut self) {
        for i in 0..self.outputs.len() {
            let (area, usable) = (self.outputs[i].rect(), self.usable_area(i));
            let name = self.outputs[i].name.clone();
            self.layout.set_output_area(&name, area, usable);
            let oled = self.outputs[i].config.oled;
            self.outputs[i].colors = aerolith_shell::colors(&self.config, oled);
        }
        self.configure_lock_surfaces();
        self.update_capture_constraints();
        self.apply_layout();
        self.shell.outputs_changed(crate::ipc::outputs(self));
        self.shell_dirty_all();
        self.queue_redraw_all();
    }

    pub fn usable_area(&self, i: usize) -> Rect {
        let o = &self.outputs[i];
        let area = o.rect();
        let zone = layer_map_for_output(&o.output).non_exclusive_zone();
        let mut usable = Rect::new(
            area.x + zone.loc.x,
            area.y + zone.loc.y,
            zone.size.w.max(1),
            zone.size.h.max(1),
        );
        let bar = if o.config.bar {
            self.shell.ui.bar_height()
        } else {
            0
        };
        match self.config.bar.edge {
            aerolith_config::BarEdge::Top => {
                let top = usable.y.max(area.y + bar);
                usable.h -= top - usable.y;
                usable.y = top;
            }
            aerolith_config::BarEdge::Bottom => {
                usable.h = usable.bottom().min(area.bottom() - bar) - usable.y;
            }
        }
        usable.h = usable.h.max(1);
        usable
    }

    pub fn clamp_to_outputs(&self, pos: Point<f64, Logical>) -> Point<f64, Logical> {
        let clamp = |r: Rect| -> Point<f64, Logical> {
            (
                pos.x
                    .clamp(r.x as f64, (r.right() as f64 - 0.01).max(r.x as f64)),
                pos.y
                    .clamp(r.y as f64, (r.bottom() as f64 - 0.01).max(r.y as f64)),
            )
                .into()
        };
        self.outputs
            .iter()
            .map(|o| clamp(o.rect()))
            .min_by(|a, b| {
                let d = |p: &Point<f64, Logical>| (p.x - pos.x).powi(2) + (p.y - pos.y).powi(2);
                d(a).total_cmp(&d(b))
            })
            .unwrap_or(pos)
    }

    // ---- layout ------------------------------------------------------------

    /// Makes windows, focus and the shell match the layout. The only place
    /// that sends sizes to windows.
    pub fn apply_layout(&mut self) {
        self.layout_dirty = false;
        let arrangement = self.layout.arrange();
        let now = Instant::now();
        let animate = self.config.theme.motion == Motion::Full && self.drag.is_none();
        // For each visible window: its output, its place, and where it slides in
        // from if its workspace was just switched to.
        let mut places = HashMap::new();
        let mut fullscreen_changed = false;
        for a in arrangement {
            let Some(i) = self.output_index(&a.output) else {
                continue;
            };
            let o = &mut self.outputs[i];
            let slide_in = (o.workspace != a.workspace).then(|| {
                let side = if a.workspace > o.workspace { 1.0 } else { -1.0 };
                (o.rect().w as f64 * 0.04).round() * side
            });
            places.extend(a.windows.iter().map(|p| (p.id, (i, *p, slide_in))));
            fullscreen_changed |= o.fullscreen != a.fullscreen;
            o.workspace = a.workspace;
            o.fullscreen = a.fullscreen;
            o.hatch_open = a.hatch_open;
            o.ground_visible =
                a.fullscreen.is_none() && !a.windows.iter().any(|p| !p.floating && !p.hatch);
            o.windows = a.windows;
        }

        let mut hidden = false;
        let ids: Vec<WindowId> = self.windows.keys().copied().collect();
        for id in ids {
            let w = self.windows.get_mut(&id).expect("listed above");
            let (old_output, old) = (w.output.take(), w.rect);
            if let Some(&(i, p, slide_in)) = places.get(&id) {
                if !animate || !w.mapped || p.fullscreen.is_some() {
                    w.slide = None;
                } else if old_output.is_none() {
                    w.slide = slide_in.map(|x| ((x, 0.0).into(), now)).or(w.slide);
                } else if (old.x, old.y) != (p.rect.x, p.rect.y) {
                    let (rest, _) = w.offset(now);
                    let from = (
                        (old.x - p.rect.x) as f64 + rest.x,
                        (old.y - p.rect.y) as f64 + rest.y,
                    );
                    w.slide = Some((from.into(), now));
                }
                w.placed = Some(p);
                w.rect = p.rect;
                w.output = Some(self.outputs[i].name.clone());
            } else {
                hidden |= old_output.is_some();
                w.placed = None;
                w.slide = None;
                if let Some(rect) = self.layout.rect_of(id) {
                    w.rect = rect;
                }
            }
            let new_output = w.output.clone();
            if old_output != new_output {
                let window = w.window.clone();
                let find = |name: &Option<String>| {
                    name.as_ref()
                        .and_then(|n| self.outputs.iter().find(|o| &o.name == n))
                        .map(|o| o.output.clone())
                };
                let (old, new) = (find(&old_output), find(&new_output));
                window.with_surfaces(|surface, states| {
                    if let Some(old) = &old {
                        old.leave(surface);
                    }
                    if let Some(new) = &new {
                        new.enter(surface);
                        let scale = new.current_scale().fractional_scale();
                        with_fractional_scale(states, |f| f.set_preferred_scale(scale));
                        smithay::wayland::compositor::send_surface_state(
                            surface,
                            states,
                            scale.ceil() as i32,
                            new.current_transform(),
                        );
                    }
                });
            }
            self.configure_window(id);
        }

        self.update_idle_inhibit();
        if hidden {
            self.arm_hidden_frames();
        }
        if fullscreen_changed {
            self.fullscreen_changed();
        }
        self.update_focus();
        self.windows_changed();
        self.queue_redraw_all();
    }

    fn configure_window(&mut self, id: WindowId) {
        use xdg_toplevel::State;
        let resizing = matches!(&self.drag, Some(Drag::Resize { id: r, .. }) if *r == id);
        let focused = self.layout.focused() == Some(id);
        let fullscreen = self.layout.fullscreen(id);
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        let visible = w.placed.is_some();
        let floating = w.placed.map(|p| p.floating);
        let size: Size<i32, Logical> = (w.rect.w, w.rect.h).into();
        let toplevel = w.toplevel();
        toplevel.with_pending_state(|state| {
            // A floating window that never got a size chooses its own.
            if visible || state.size.is_none() {
                state.size = Some(size);
            }
            let mut set = |s, on| {
                if on {
                    state.states.set(s);
                } else {
                    state.states.unset(s);
                }
            };
            set(State::Activated, focused);
            set(State::Suspended, !visible);
            set(State::Resizing, resizing);
            set(State::Fullscreen, fullscreen == Some(FullscreenKind::Full));
            set(
                State::Maximized,
                fullscreen == Some(FullscreenKind::Maximized),
            );
            if let Some(floating) = floating {
                for s in [
                    State::TiledLeft,
                    State::TiledRight,
                    State::TiledTop,
                    State::TiledBottom,
                ] {
                    set(s, !floating);
                }
            }
        });
        if toplevel.is_initial_configure_sent() {
            let sent = toplevel.send_pending_configure();
            w.configured = sent.or(w.configured);
        }
    }

    /// xdg-shell wants an answer to every state request, even if nothing changes.
    pub fn answer_state_request(&mut self, id: WindowId) {
        if self.layout_dirty {
            self.apply_layout();
        }
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        if w.toplevel().is_initial_configure_sent() {
            w.configured = Some(w.toplevel().send_configure());
        }
    }

    /// The host window or terminal took the keyboard away.
    pub fn release_all_keys(&mut self) {
        let keyboard = self.keyboard.clone();
        for code in keyboard.pressed_keys() {
            self.key(
                code,
                false,
                smithay::backend::input::InputTime::now(),
                false,
            );
        }
        self.input.release_binds();
    }

    pub fn update_vrr(&mut self) {
        for o in &self.outputs {
            let on = match o.config.vrr {
                Vrr::Off => false,
                Vrr::On => true,
                Vrr::Fullscreen => o.fullscreen.is_some(),
            };
            self.backend.set_vrr(&o.name, on);
        }
    }

    /// VRR, notifications and shell buffers follow fullscreen.
    fn fullscreen_changed(&mut self) {
        self.update_vrr();
        self.shell.outputs_changed(crate::ipc::outputs(self));
        self.shell_dirty_all();
    }

    /// Moves the pointer without telling any client.
    pub fn set_pointer_pos(&mut self, to: Point<f64, Logical>) {
        self.pointer_pos = to;
        self.pointer.set_location(to);
    }

    /// Decides who has the keyboard. Not from a seat callback: the seat is
    /// locked there.
    pub fn update_focus(&mut self) {
        let target = self.wanted_focus();
        if let Some((root, mut grab)) = self.popup_grab.take()
            && !grab.has_ended()
        {
            if target.as_ref() == Some(&root) {
                // The menu passes keys on by itself.
                self.popup_grab = Some((root, grab));
                return;
            }
            grab.ungrab(smithay::desktop::PopupUngrabStrategy::All);
            self.keyboard.clone().unset_grab(self);
        }
        if self.keyboard.current_focus() != target {
            self.keyboard
                .clone()
                .set_focus(self, target, SERIAL_COUNTER.next_serial());
        }
        if let Some(id) = self.layout.focused()
            && let Some(w) = self.windows.get_mut(&id)
        {
            w.urgent = false;
        }
    }

    fn wanted_focus(&mut self) -> Option<WlSurface> {
        if self.lock.is_locked() {
            let i = self
                .focused_output()
                .or((!self.outputs.is_empty()).then_some(0))?;
            return self.outputs[i]
                .lock_surface
                .as_ref()
                .map(|s| s.wl_surface().clone());
        }
        if self.shell.ui.panel().is_some() {
            return None;
        }
        for o in &self.outputs {
            let map = layer_map_for_output(&o.output);
            let exclusive = map.layers().rev().find(|l| {
                let s = l.cached_state();
                s.keyboard_interactivity == KeyboardInteractivity::Exclusive
                    && matches!(s.layer, Layer::Top | Layer::Overlay)
                    && l.alive()
            });
            if let Some(layer) = exclusive {
                return Some(layer.wl_surface().clone());
            }
        }
        if let Some(surface) = &self.layer_focus {
            let usable = self.outputs.iter().any(|o| {
                layer_map_for_output(&o.output)
                    .layer_for_surface(surface, WindowSurfaceType::TOPLEVEL)
                    .is_some_and(|l| l.can_receive_keyboard_focus())
            });
            if usable && surface.alive() {
                return Some(surface.clone());
            }
            self.layer_focus = None;
        }
        let w = self.layout.focused().and_then(|id| self.windows.get(&id))?;
        if w.mapped {
            return Some(w.surface().clone());
        }
        // Clients do not expect keys before they have drawn (foot crashes), so
        // the last window keeps them until the new one is there.
        let current = self.keyboard.current_focus()?;
        let last = self
            .window_for(&current)
            .and_then(|id| self.windows.get(&id))?;
        (last.mapped && last.placed.is_some()).then_some(current)
    }

    // ---- windows -----------------------------------------------------------

    /// First commit of a toplevel: decide where it goes and tell it its size.
    pub fn admit_window(&mut self, window: Window) {
        let toplevel = window
            .toplevel()
            .expect("only xdg toplevels are managed")
            .clone();
        let surface = toplevel.wl_surface().clone();
        // Not inside `with_states`: both take the surface's lock.
        let wants_fullscreen =
            toplevel.with_pending_state(|p| p.states.contains(xdg_toplevel::State::Fullscreen));
        let (title, app_id, parent, modal) = with_states(&surface, |states| {
            let data = states
                .data_map
                .get::<XdgToplevelSurfaceData>()
                .expect("toplevel role")
                .lock()
                .unwrap();
            (
                clean(data.title.as_deref().unwrap_or_default()),
                clean(data.app_id.as_deref().unwrap_or_default()),
                data.parent.clone(),
                data.dialog_hint == smithay::wayland::shell::xdg::dialog::ToplevelDialogHint::Modal,
            )
        });
        let (min, max) = with_states(&surface, |states| {
            let mut guard = states
                .cached_state
                .get::<smithay::wayland::shell::xdg::SurfaceCachedState>();
            let c = guard.current();
            (c.min_size, c.max_size)
        });
        let rule = self.config.rule_for(&app_id, &title);
        let parent = parent.as_ref().and_then(|p| self.window_for(p));
        let fixed = min.w > 0 && min.h > 0 && min == max;
        let floating = rule.floating.unwrap_or(parent.is_some() || modal || fixed);
        let fullscreen = if rule.fullscreen.unwrap_or(wants_fullscreen) {
            Some(FullscreenKind::Full)
        } else {
            // Not for "maximized": browsers remember it, and tiled is what the
            // user wants here.
            None
        };
        let id = self.next_id;
        self.next_id += 1;
        let pid = self
            .dh
            .get_client(surface.id())
            .ok()
            .and_then(|c| c.get_credentials(&self.dh).ok())
            .map(|c| c.pid);
        let handle = self
            .proto
            .foreign_toplevels
            .new_toplevel::<Self>(title.clone(), app_id.clone());
        self.windows.insert(
            id,
            Mapped {
                id,
                window,
                rect: Rect::default(),
                placed: None,
                output: None,
                mapped: false,
                opened: None,
                slide: None,
                drag_offset: Point::default(),
                title,
                app_id,
                pid,
                urgent: false,
                handle,
                configured: None,
            },
        );
        let chooses_size = floating && rule.size.is_none() && fullscreen.is_none();
        self.layout.insert(
            id,
            aerolith_layout::Insert {
                workspace: rule.workspace,
                floating,
                size: rule.size.or(fixed.then_some((min.w, min.h))),
                parent,
                fullscreen,
                no_focus: rule.no_focus,
                parked: rule.parked,
            },
        );
        self.apply_layout();
        if chooses_size {
            toplevel.with_pending_state(|s| s.size = None);
        }
        let bounds = self
            .focused_output()
            .map(|i| self.usable_area(i))
            .map(|r| Size::<i32, Logical>::from((r.w, r.h)));
        toplevel.with_pending_state(|s| s.bounds = bounds);
        let serial = toplevel.send_configure();
        if let Some(w) = self.windows.get_mut(&id) {
            w.configured = Some(serial);
        }
    }

    /// The window got its first buffer.
    pub fn window_mapped(&mut self, id: WindowId) {
        let animate = self.config.theme.motion != Motion::Off;
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        w.mapped = true;
        w.opened = animate.then(Instant::now);
        let size = w.window.geometry().size;
        let floating = w
            .placed
            .is_some_and(|p| p.floating && p.fullscreen.is_none());
        if floating && size.w > 0 && size.h > 0 && (size.w, size.h) != (w.rect.w, w.rect.h) {
            // It chose its own size: keep it centred where the layout put it.
            let (cx, cy) = w.rect.center();
            let rect = Rect::new(cx - size.w / 2, cy - size.h / 2, size.w, size.h);
            self.layout.set_floating_rect(id, rect);
        }
        self.apply_layout();
        self.refresh_pointer();
    }

    pub fn remove_window(&mut self, id: WindowId) {
        if matches!(&self.drag, Some(d) if d.id() == id) {
            self.drag = None;
        }
        let Some(w) = self.windows.remove(&id) else {
            return;
        };
        self.proto.foreign_toplevels.remove_toplevel(&w.handle);
        self.blocks.forget_window(id);
        self.layout.remove(id);
        self.apply_layout();
        self.refresh_pointer();
    }

    /// Title, app id, focus or place of a window changed: tell the shell and IPC.
    pub fn windows_changed(&mut self) {
        let windows = self.window_infos();
        let workspaces = self.workspace_infos();
        self.ipc.publish(&windows, &workspaces);
        let dirty = self
            .shell
            .windows_changed(windows, workspaces, self.layout.hatch_open());
        self.shell_dirty(dirty);
    }

    pub fn window_infos(&self) -> Vec<WindowInfo> {
        let focused = self.layout.focused();
        let mut list: Vec<WindowInfo> = self
            .windows
            .values()
            .filter(|w| w.mapped)
            .map(|w| WindowInfo {
                id: w.id,
                title: w.title.clone(),
                app_id: w.app_id.clone(),
                workspace: self.layout.workspace_of(w.id),
                rect: w.rect,
                focused: focused == Some(w.id),
                floating: w.placed.is_some_and(|p| p.floating),
                fullscreen: self.layout.fullscreen(w.id) == Some(FullscreenKind::Full),
                pid: w.pid,
            })
            .collect();
        list.sort_by_key(|w| (w.workspace.unwrap_or(u32::MAX), w.id));
        list
    }

    pub fn workspace_infos(&self) -> Vec<aerolith_types::WorkspaceInfo> {
        self.layout
            .workspaces()
            .into_iter()
            .map(|w| aerolith_types::WorkspaceInfo {
                id: w.id,
                name: self
                    .config
                    .workspace_names
                    .get(&w.id)
                    .cloned()
                    .unwrap_or_else(|| w.id.to_string()),
                output: w.output,
                windows: w.windows.len(),
                visible: w.visible,
                focused: w.focused,
                urgent: w
                    .windows
                    .iter()
                    .any(|id| self.windows.get(id).is_some_and(|m| m.urgent)),
            })
            .collect()
    }

    /// The popup must stay on its output.
    pub fn unconstrain_popup(&self, popup: &smithay::wayland::shell::xdg::PopupSurface) {
        use smithay::desktop::{PopupKind, find_popup_root_surface, get_popup_toplevel_coords};
        let kind = PopupKind::Xdg(popup.clone());
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        let (origin, output): (Point<i32, Logical>, Rect) = if let Some(id) = self.window_for(&root)
        {
            let w = &self.windows[&id];
            let Some(i) = w.output.as_deref().and_then(|n| self.output_index(n)) else {
                return;
            };
            ((w.rect.x, w.rect.y).into(), self.outputs[i].rect())
        } else {
            let found = self.outputs.iter().find_map(|o| {
                let map = layer_map_for_output(&o.output);
                let layer = map.layer_for_surface(&root, WindowSurfaceType::TOPLEVEL)?;
                let geo = map.layer_geometry(layer)?;
                let r = o.rect();
                Some((geo.loc + Point::from((r.x, r.y)), r))
            });
            let Some(found) = found else { return };
            found
        };
        let mut target = Rectangle::new((output.x, output.y).into(), (output.w, output.h).into());
        target.loc -= get_popup_toplevel_coords(&kind) + origin;
        popup.with_pending_state(|s| s.geometry = s.positioner.get_unconstrained_geometry(target));
    }

    // ---- main loop ---------------------------------------------------------

    /// After every event-loop iteration, before sleeping again.
    pub fn after_dispatch(&mut self) {
        self.stats.loop_wakeups += 1;
        self.popups.cleanup();
        self.check_lock_client();
        if self.layout_dirty && self.drag.is_none() {
            self.apply_layout();
        }
        if self.pointer_stale {
            self.refresh_pointer_now();
        }
        self.submit_shell_jobs();
        self.render_if_needed();
        if let Err(err) = self.dh.flush_clients() {
            warn!("flush: {err}");
        }
    }

    pub fn reload_config(&mut self) {
        let (config, problems) = Config::load(&self.config_path);
        for p in &problems {
            warn!(line = ?p.line, "config: {}", p.message);
        }
        self.ipc.config_reloaded(&problems);
        if *self.config == config
            && self.shell.ui.model.config_errors.is_empty()
            && problems.is_empty()
        {
            return; // Our own change, seen again by the file watch.
        }
        let old = std::mem::replace(&mut self.config, Arc::new(config));
        let config = self.config.clone();
        self.layout.set_options(layout_options(&config));
        if old.input != config.input {
            if let Err(err) = self
                .keyboard
                .clone()
                .set_xkb_config(self, xkb_config(&config.input))
            {
                warn!("keyboard layout rejected: {err:?}");
            }
            self.keyboard
                .change_repeat_info(config.input.repeat_rate, config.input.repeat_delay);
            self.cursors = Cursors::new(&config.input.cursor_theme, config.input.cursor_size);
            self.backend.configure_input(&config.input);
        }
        self.shell.config_changed(config.clone(), problems);
        self.idle.reset();
        if old.outputs != config.outputs {
            crate::backend::reconfigure_outputs(self);
            self.place_outputs();
            self.update_vrr();
        }
        self.outputs_changed();
    }
}

/// From the DPI: 1.0 up to about 125 dpi, then in quarter steps. A window on
/// another desktop takes the scale of that desktop.
fn default_scale(output: &Output) -> f64 {
    if output.name() == crate::backend::winit::NAME {
        return output.current_scale().fractional_scale().clamp(0.5, 4.0);
    }
    let mm = output.physical_properties().size;
    let Some(mode) = output.current_mode() else {
        return 1.0;
    };
    if mm.w < 100 || mm.h < 50 {
        return 1.0;
    }
    let dpi = mode.size.w as f64 / (mm.w as f64 / 25.4);
    // Desktop monitors are further away than laptop panels.
    let base = if mm.w < 400 { 120.0 } else { 105.0 };
    ((dpi / base * 4.0).round() / 4.0).clamp(1.0, 3.0)
}

/// Client text: no control characters, bounded.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).take(512).collect()
}
