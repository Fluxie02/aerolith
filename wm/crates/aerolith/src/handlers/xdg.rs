//! xdg-shell windows, popups and decorations.

use aerolith_layout::FullscreenKind;
use smithay::desktop::{
    PopupKeyboardGrab, PopupKind, PopupPointerGrab, PopupUngrabStrategy, Window, find_popup_root_surface,
};
use smithay::input::Seat;
use smithay::input::pointer::Focus;
use smithay::output::Output;
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode;
use smithay::reexports::wayland_protocols::xdg::shell::server::xdg_toplevel;
use smithay::reexports::wayland_server::protocol::{wl_output::WlOutput, wl_seat::WlSeat};
use smithay::utils::Serial;
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::xdg::decoration::XdgDecorationHandler;
use smithay::wayland::shell::xdg::dialog::XdgDialogHandler;
use smithay::wayland::shell::xdg::{
    PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
};
use tracing::debug;

use crate::state::{Aerolith, clean};

impl XdgShellHandler for Aerolith {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.proto.xdg_shell
    }

    fn new_toplevel(&mut self, surface: ToplevelSurface) {
        // Title, app id and parent arrive before the first commit; see `admit_window`.
        self.pending.push(Window::new_wayland_window(surface));
    }
    fn toplevel_destroyed(&mut self, surface: ToplevelSurface) {
        self.pending.retain(|w| w.toplevel() != Some(&surface));
        if let Some(id) = self.window_for(surface.wl_surface()) {
            self.remove_window(id);
        }
    }

    fn new_popup(&mut self, surface: PopupSurface, _: PositionerState) {
        self.unconstrain_popup(&surface);
        if let Err(err) = self.popups.track_popup(PopupKind::from(surface)) {
            debug!("popup: {err}");
        }
    }
    fn reposition_request(
        &mut self,
        surface: PopupSurface,
        positioner: PositionerState,
        token: u32,
    ) {
        surface.with_pending_state(|state| {
            state.geometry = positioner.get_geometry();
            state.positioner = positioner;
        });
        self.unconstrain_popup(&surface);
        surface.send_repositioned(token);
    }
    fn popup_destroyed(&mut self, surface: PopupSurface) {
        if let Ok(owner) = find_popup_root_surface(&PopupKind::from(surface)) {
            self.queue_redraw_for(&owner);
        } else {
            self.queue_redraw_all();
        }
        self.pointer_stale = true;
    }

    fn grab(&mut self, surface: PopupSurface, seat: WlSeat, serial: Serial) {
        let Some(seat) = Seat::<Self>::from_resource(&seat) else {
            return;
        };
        let kind = PopupKind::from(surface);
        let Ok(root) = find_popup_root_surface(&kind) else {
            return;
        };
        if self.lock.is_locked() || self.shell.ui.panel().is_some() {
            let _ = smithay::desktop::PopupManager::dismiss_popup(&root, &kind);
            return;
        }
        let Ok(mut grab) = self.popups.grab_popup(root.clone(), kind, &seat, serial) else {
            return;
        };
        let (keyboard, pointer) = (self.keyboard.clone(), self.pointer.clone());
        let ours = grab.previous_serial().unwrap_or(serial);
        if (keyboard.is_grabbed() && !(keyboard.has_grab(serial) || keyboard.has_grab(ours)))
            || (pointer.is_grabbed() && !(pointer.has_grab(serial) || pointer.has_grab(ours)))
        {
            grab.ungrab(PopupUngrabStrategy::All);
            return;
        }
        keyboard.set_focus(self, grab.current_grab(), serial);
        keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
        pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
        self.popup_grab = Some((root, grab));
    }

    fn move_request(&mut self, surface: ToplevelSurface, _: WlSeat, serial: Serial) {
        if self.pointer.has_grab(serial)
            && let Some(id) = self.window_for(surface.wl_surface())
        {
            self.start_move(id);
        }
    }
    fn resize_request(
        &mut self,
        surface: ToplevelSurface,
        _: WlSeat,
        serial: Serial,
        edge: xdg_toplevel::ResizeEdge,
    ) {
        use xdg_toplevel::ResizeEdge as E;
        if self.pointer.has_grab(serial)
            && let Some(id) = self.window_for(surface.wl_surface())
        {
            let left = matches!(edge, E::Left | E::TopLeft | E::BottomLeft);
            let top = matches!(edge, E::Top | E::TopLeft | E::TopRight);
            let horizontal = !matches!(edge, E::Top | E::Bottom);
            let vertical = !matches!(edge, E::Left | E::Right);
            self.start_resize(id, left, top, horizontal, vertical);
        }
    }

    fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<WlOutput>) {
        surface.with_pending_state(|s| {
            s.states.set(xdg_toplevel::State::Fullscreen);
        });
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        // Moving a window between monitors is the user's business, except
        // when it asks for one that shows a workspace of its own.
        let wanted = output
            .as_ref()
            .and_then(Output::from_resource)
            .and_then(|o| self.output_index(&o.name()));
        if let Some(i) = wanted
            && self.windows[&id].output.as_deref() != Some(self.outputs[i].name.as_str())
        {
            let workspace = self.outputs[i].workspace;
            self.layout.move_to_workspace(id, workspace, true);
        }
        self.layout.set_fullscreen(id, Some(FullscreenKind::Full));
        self.layout_dirty = true;
        self.answer_state_request(id);
    }
    fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
        surface.with_pending_state(|s| {
            s.states.unset(xdg_toplevel::State::Fullscreen);
        });
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        if self.layout.fullscreen(id) == Some(FullscreenKind::Full) {
            self.layout.set_fullscreen(id, None);
            self.layout_dirty = true;
        }
        self.answer_state_request(id);
    }
    fn maximize_request(&mut self, surface: ToplevelSurface) {
        surface.with_pending_state(|s| {
            s.states.set(xdg_toplevel::State::Maximized);
        });
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        // The maximize button in a client's title bar works as a toggle.
        if self.layout.fullscreen(id).is_none() {
            self.layout
                .set_fullscreen(id, Some(FullscreenKind::Maximized));
            self.layout_dirty = true;
        }
        self.answer_state_request(id);
    }
    fn unmaximize_request(&mut self, surface: ToplevelSurface) {
        surface.with_pending_state(|s| {
            s.states.unset(xdg_toplevel::State::Maximized);
        });
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        if self.layout.fullscreen(id) == Some(FullscreenKind::Maximized) {
            self.layout.set_fullscreen(id, None);
            self.layout_dirty = true;
        }
        self.answer_state_request(id);
    }

    fn title_changed(&mut self, surface: ToplevelSurface) {
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        let title = role_text(&surface, |d| d.title.as_deref());
        let w = self.windows.get_mut(&id).expect("just found");
        if w.title != title {
            w.handle.send_title(&title);
            w.handle.send_done();
            w.title = title;
            self.titles_changed();
        }
    }
    fn app_id_changed(&mut self, surface: ToplevelSurface) {
        let Some(id) = self.window_for(surface.wl_surface()) else {
            return;
        };
        let app_id = role_text(&surface, |d| d.app_id.as_deref());
        let w = self.windows.get_mut(&id).expect("just found");
        if w.app_id != app_id {
            w.handle.send_app_id(&app_id);
            w.handle.send_done();
            w.app_id = app_id;
            self.titles_changed();
        }
    }
}

fn role_text(
    surface: &ToplevelSurface,
    get: impl Fn(&smithay::wayland::shell::xdg::XdgToplevelSurfaceRoleAttributes) -> Option<&str>,
) -> String {
    with_states(surface.wl_surface(), |states| {
        let data = states
            .data_map
            .get::<XdgToplevelSurfaceData>()
            .expect("toplevel role")
            .lock()
            .unwrap();
        clean(get(&data).unwrap_or_default())
    })
}

impl XdgDialogHandler for Aerolith {}

/// Windows draw no title bars: the compositor does the framing.
impl XdgDecorationHandler for Aerolith {
    fn new_decoration(&mut self, toplevel: ToplevelSurface) {
        server_side(&toplevel);
    }
    fn request_mode(&mut self, toplevel: ToplevelSurface, _: Mode) {
        server_side(&toplevel);
    }
    fn unset_mode(&mut self, toplevel: ToplevelSurface) {
        server_side(&toplevel);
    }
    fn decoration_destroyed(&mut self, _: ToplevelSurface) {}
}

fn server_side(toplevel: &ToplevelSurface) {
    toplevel.with_pending_state(|s| s.decoration_mode = Some(Mode::ServerSide));
    if toplevel.is_initial_configure_sent() {
        toplevel.send_pending_configure();
    }
}
