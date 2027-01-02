//! Wayland protocol handlers. Each translates a request into a change of
//! `Aerolith`; decisions live in `state.rs`, `input.rs` and the layout crate.

mod compositor;
mod layer;
mod lock;
mod xdg;

use std::os::unix::io::OwnedFd;
use std::sync::Arc;
use std::time::Duration;

use smithay::backend::allocator::dmabuf::Dmabuf;
use smithay::backend::input::InputEvent;
use smithay::backend::renderer::ImportDma;
use smithay::desktop::{PopupKind, PopupManager};
use smithay::input::dnd::{DnDGrab, DndGrabHandler, DndTarget, GrabType, Source};
use smithay::input::keyboard::LedState;
use smithay::input::pointer::{CursorImageStatus, Focus, PointerHandle};
use smithay::input::tablet::TabletSeatHandler;
use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::reexports::wayland_server::Resource;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::utils::{Logical, Point, Rectangle, Serial};
use smithay::wayland::compositor::{get_parent, with_states};
use smithay::wayland::dmabuf::{
    DmabufFeedback, DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier,
};
use smithay::wayland::drm_syncobj::{DrmSyncobjHandler, DrmSyncobjState};
use smithay::wayland::foreign_toplevel_list::{
    ForeignToplevelListHandler, ForeignToplevelListState,
};
use smithay::wayland::fractional_scale::{FractionalScaleHandler, with_fractional_scale};
use smithay::wayland::idle_inhibit::IdleInhibitHandler;
use smithay::wayland::idle_notify::{IdleNotifierHandler, IdleNotifierState};
use smithay::wayland::input_method::{InputMethodHandler, PopupSurface as ImPopup};
use smithay::wayland::keyboard_shortcuts_inhibit::{
    KeyboardShortcutsInhibitHandler, KeyboardShortcutsInhibitState, KeyboardShortcutsInhibitor,
};
use smithay::wayland::output::OutputHandler;
use smithay::wayland::pointer_constraints::{
    ConstraintRemove, PointerConstraint, PointerConstraintsHandler, with_pointer_constraint,
};
use smithay::wayland::security_context::{
    SecurityContext, SecurityContextHandler, SecurityContextListenerSource,
};
use smithay::wayland::selection::data_device::{
    DataDeviceHandler, DataDeviceState, WaylandDndGrabHandler, set_data_device_focus,
};
use smithay::wayland::selection::ext_data_control;
use smithay::wayland::selection::primary_selection::{
    PrimarySelectionHandler, PrimarySelectionState, set_primary_focus,
};
use smithay::wayland::selection::wlr_data_control;
use smithay::wayland::selection::{SelectionHandler, SelectionTarget};
use smithay::wayland::shm::{ShmHandler, ShmState};
use smithay::wayland::text_input::TextInputActivation;
use smithay::wayland::virtual_keyboard::{
    VirtualKeyboardBackend, VirtualKeyboardHandler, VirtualKeyboardSpecialEvent,
};
use smithay::wayland::virtual_pointer::{VirtualPointerBackend, VirtualPointerHandler};
use smithay::wayland::xdg_activation::{
    XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData,
};
use smithay::wayland::xdg_foreign::{XdgForeignHandler, XdgForeignState};
use tracing::{debug, warn};

pub use layer::layer_origin;

use crate::state::{Aerolith, ClientState};

smithay::delegate_dispatch2!(Aerolith);

impl SeatHandler for Aerolith {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;

    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.proto.seat
    }
    fn focus_changed(&mut self, seat: &Seat<Self>, target: Option<&WlSurface>) {
        let client = target.and_then(|s| self.dh.get_client(s.id()).ok());
        set_data_device_focus(&self.dh, seat, client.clone());
        set_primary_focus(&self.dh, seat, client);
    }
    fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
        // The same surface may have a new hotspot.
        if matches!(image, CursorImageStatus::Surface(_)) {
            self.queue_redraw_at_pointer();
        }
        self.set_cursor(image);
    }
    fn led_state_changed(&mut self, _: &Seat<Self>, leds: LedState) {
        self.backend.set_leds(leds);
        self.shell.set_caps_lock(leds.caps.unwrap_or(false));
        self.shell_dirty(crate::shell_host::Dirty::LOCK);
    }
}

impl TabletSeatHandler for Aerolith {
    type ToolFocus = WlSurface;
}
impl OutputHandler for Aerolith {}
impl TextInputActivation for Aerolith {}

// ---- clipboard and drag and drop -------------------------------------------

impl SelectionHandler for Aerolith {
    /// Data the compositor itself offers: screenshots.
    type SelectionUserData = Arc<Vec<u8>>;

    fn send_selection(
        &mut self,
        _: SelectionTarget,
        _: String,
        fd: OwnedFd,
        _: Seat<Self>,
        data: &Arc<Vec<u8>>,
    ) {
        let data = data.clone();
        // The reader decides the pace: never write to it from the main thread.
        let _ = std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                use std::io::Write;
                let _ = std::fs::File::from(fd).write_all(&data);
            });
    }
}
impl DataDeviceHandler for Aerolith {
    fn data_device_state(&mut self) -> &mut DataDeviceState {
        &mut self.proto.data_device
    }
}
impl PrimarySelectionHandler for Aerolith {
    fn primary_selection_state(&mut self) -> &mut PrimarySelectionState {
        &mut self.proto.primary_selection
    }
}
impl wlr_data_control::DataControlHandler for Aerolith {
    fn data_control_state(&mut self) -> &mut wlr_data_control::DataControlState {
        &mut self.proto.wlr_data_control
    }
}
impl ext_data_control::DataControlHandler for Aerolith {
    fn data_control_state(&mut self) -> &mut ext_data_control::DataControlState {
        &mut self.proto.ext_data_control
    }
}
impl WaylandDndGrabHandler for Aerolith {
    fn dnd_requested<S: Source>(
        &mut self,
        source: S,
        icon: Option<WlSurface>,
        seat: Seat<Self>,
        serial: Serial,
        type_: GrabType,
    ) {
        let GrabType::Pointer = type_ else {
            source.cancel();
            return;
        };
        let pointer = self.pointer.clone();
        let Some(start) = pointer.grab_start_data() else {
            source.cancel();
            return;
        };
        self.dnd_icon = icon.map(|s| (s, Point::default()));
        let grab = DnDGrab::new_pointer(&self.dh, start, source, seat);
        pointer.set_grab(self, grab, serial, Focus::Keep);
    }
}
impl DndGrabHandler for Aerolith {
    fn dropped(
        &mut self,
        _: Option<DndTarget<'_, Self>>,
        _: bool,
        _: Seat<Self>,
        _: Point<f64, Logical>,
    ) {
        self.dnd_icon = None;
        self.queue_redraw_all();
    }
    fn cancelled(&mut self, _: Seat<Self>, _: Point<f64, Logical>) {
        self.dnd_icon = None;
        self.queue_redraw_all();
    }
}

// ---- buffers ---------------------------------------------------------------

impl ShmHandler for Aerolith {
    fn shm_state(&self) -> &ShmState {
        &self.proto.shm
    }
}
impl DmabufHandler for Aerolith {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.proto.dmabuf
    }
    fn dmabuf_imported(&mut self, _: &DmabufGlobal, dmabuf: Dmabuf, notifier: ImportNotifier) {
        let ok = self
            .backend
            .renderer()
            .is_some_and(|r| r.import_dmabuf(&dmabuf, None).is_ok());
        if ok {
            if let Some(node) = self.backend.render_node()
                && dmabuf.node().is_none()
            {
                dmabuf.set_node(node);
            }
            let _ = notifier.successful::<Self>();
        } else {
            debug!("a client buffer could not be imported");
            notifier.failed();
        }
    }
    fn new_surface_feedback(&mut self, _: &WlSurface, _: &DmabufGlobal) -> Option<DmabufFeedback> {
        None
    }
}
impl DrmSyncobjHandler for Aerolith {
    fn drm_syncobj_state(&mut self) -> Option<&mut DrmSyncobjState> {
        self.backend.syncobj()
    }
}

// ---- windows seen by others ------------------------------------------------

impl ForeignToplevelListHandler for Aerolith {
    fn foreign_toplevel_list_state(&mut self) -> &mut ForeignToplevelListState {
        &mut self.proto.foreign_toplevels
    }
}
impl XdgForeignHandler for Aerolith {
    fn xdg_foreign_state(&mut self) -> &mut XdgForeignState {
        &mut self.proto.foreign
    }
}
impl XdgActivationHandler for Aerolith {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.proto.activation
    }
    /// A token is worth focus only if the client had the user's attention when
    /// it asked for it. Others still get a token; using it marks the window urgent.
    fn token_created(&mut self, _: XdgActivationToken, data: XdgActivationTokenData) -> bool {
        let trusted = data.serial.as_ref().is_some_and(|(serial, seat)| {
            Seat::from_resource(seat) == Some(self.seat.clone())
                && [self.keyboard.last_enter(), self.pointer.last_enter()]
                    .into_iter()
                    .flatten()
                    .any(|last| serial.is_no_older_than(&last))
        });
        data.user_data
            .insert_if_missing_threadsafe(|| Attention(trusted));
        true
    }
    fn request_activation(
        &mut self,
        token: XdgActivationToken,
        data: XdgActivationTokenData,
        surface: WlSurface,
    ) {
        self.proto.activation.remove_token(&token);
        let Some(id) = self.window_for(&surface) else {
            return;
        };
        let trusted = data.user_data.get::<Attention>().is_some_and(|a| a.0);
        if trusted && data.timestamp.elapsed() < Duration::from_secs(10) {
            self.layout.focus(id);
            self.layout_dirty = true;
        } else if self.layout.focused() != Some(id)
            && let Some(w) = self.windows.get_mut(&id)
        {
            w.urgent = true;
            self.windows_changed();
            self.queue_redraw_all();
        }
    }
}
/// Whether an activation token came with user input.
struct Attention(bool);

impl SecurityContextHandler for Aerolith {
    fn context_created(&mut self, source: SecurityContextListenerSource, context: SecurityContext) {
        let inserted = self.handle.insert_source(source, move |stream, _, state| {
            let client = ClientState {
                security_context: Some(context.clone()),
                ..Default::default()
            };
            if let Err(err) = state.dh.insert_client(stream, Arc::new(client)) {
                warn!("could not accept a sandboxed client: {err}");
            }
        });
        if let Err(err) = inserted {
            warn!("security context: {err}");
        }
    }
}

// ---- input related ---------------------------------------------------------

impl InputMethodHandler for Aerolith {
    fn new_popup(&mut self, surface: ImPopup) {
        if let Err(err) = self.popups.track_popup(PopupKind::from(surface)) {
            debug!("input method popup: {err}");
        }
    }
    fn popup_repositioned(&mut self, _: ImPopup) {}
    fn dismiss_popup(&mut self, surface: ImPopup) {
        if let Some(parent) = surface.get_parent().map(|p| p.surface.clone()) {
            let _ = PopupManager::dismiss_popup(&parent, &PopupKind::from(surface));
        }
    }
    fn parent_geometry(&self, parent: &WlSurface) -> Rectangle<i32, Logical> {
        self.window_for(parent)
            .map(|id| self.windows[&id].window.geometry())
            .unwrap_or_default()
    }
}
impl KeyboardShortcutsInhibitHandler for Aerolith {
    fn keyboard_shortcuts_inhibit_state(&mut self) -> &mut KeyboardShortcutsInhibitState {
        &mut self.proto.shortcuts_inhibit
    }
    fn new_inhibitor(&mut self, inhibitor: KeyboardShortcutsInhibitor) {
        inhibitor.activate();
    }
}
impl PointerConstraintsHandler for Aerolith {
    fn new_constraint(&mut self, surface: &WlSurface, pointer: &PointerHandle<Self>) {
        if pointer.current_focus().as_ref() == Some(surface) {
            with_pointer_constraint(surface, pointer, |c| {
                if let Some(c) = c {
                    c.activate();
                }
            });
        }
    }
    fn remove_constraint(
        &mut self,
        surface: &WlSurface,
        _: &PointerHandle<Self>,
        why: ConstraintRemove,
    ) {
        // The game says where the cursor was drawn; put it there when it lets go.
        let Some((hint_surface, hint)) = self.input.position_hint.take() else {
            return;
        };
        if &hint_surface == surface
            && let ConstraintRemove::Destroyed(PointerConstraint::Locked(_)) = why
            && let Some(origin) = self.surface_origin(surface)
        {
            let pos = self.clamp_to_outputs(origin + hint);
            self.set_pointer_pos(pos);
            self.queue_redraw_at_pointer();
        }
    }
    fn cursor_position_hint(
        &mut self,
        surface: &WlSurface,
        pointer: &PointerHandle<Self>,
        at: Point<f64, Logical>,
    ) {
        if with_pointer_constraint(surface, pointer, |c| c.is_some_and(|c| c.is_active())) {
            self.input.position_hint = Some((surface.clone(), at));
        }
    }
}
impl VirtualKeyboardHandler for Aerolith {
    fn process_virtual_keyboard_event(&mut self, event: InputEvent<VirtualKeyboardBackend>) {
        let keyboard = self.keyboard.clone();
        match event {
            InputEvent::DeviceAdded { device }
            | InputEvent::Special(VirtualKeyboardSpecialEvent::KeymapChanged { device }) => {
                if let Some(keymap) = device.keymap() {
                    self.input.virtual_keymap = true;
                    if let Err(err) = keyboard.set_keymap_from_keymap_file(self, keymap) {
                        warn!("virtual keyboard keymap: {err:?}");
                    }
                }
            }
            InputEvent::Special(VirtualKeyboardSpecialEvent::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            }) => {
                keyboard.with_xkb_state(self, |mut context| {
                    context.set_modifier_mask(mods_depressed, mods_latched, mods_locked, group)
                });
            }
            InputEvent::Keyboard { event } => {
                self.on_keyboard::<VirtualKeyboardBackend>(event, true)
            }
            _ => {}
        }
    }
}
impl VirtualPointerHandler for Aerolith {
    fn process_virtual_pointer_event(&mut self, event: InputEvent<VirtualPointerBackend>) {
        self.process_input(event);
    }
}
impl IdleNotifierHandler for Aerolith {
    fn idle_notifier_state(&mut self) -> &mut IdleNotifierState<Self> {
        &mut self.proto.idle_notifier
    }
}
impl IdleInhibitHandler for Aerolith {
    fn inhibit(&mut self, surface: WlSurface) {
        self.idle.inhibitors.insert(surface);
        self.update_idle_inhibit();
    }
    fn uninhibit(&mut self, surface: WlSurface) {
        self.idle.inhibitors.remove(&surface);
        self.update_idle_inhibit();
    }
}

// ---- misc ------------------------------------------------------------------

impl FractionalScaleHandler for Aerolith {
    /// A window does not know its output before it is mapped; the focused one
    /// is where it will most likely open.
    fn new_fractional_scale(&mut self, surface: WlSurface) {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        let on = self
            .window_for(&root)
            .and_then(|id| self.windows[&id].output.clone());
        let i = on
            .and_then(|n| self.output_index(&n))
            .or(self.focused_output());
        if let Some(i) = i {
            let scale = self.outputs[i].scale();
            with_states(&surface, |states| {
                with_fractional_scale(states, |f| f.set_preferred_scale(scale))
            });
        }
    }
}
