//! ext-session-lock: lock screens other than the built-in one.

use smithay::output::Output;
use smithay::reexports::wayland_protocols::ext::session_lock::v1::server::ext_session_lock_v1::ExtSessionLockV1;
use smithay::reexports::wayland_server::protocol::wl_output::WlOutput;
use smithay::wayland::session_lock::{
    LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
};

use crate::state::Aerolith;

impl SessionLockHandler for Aerolith {
    fn lock_state(&mut self) -> &mut SessionLockManagerState {
        &mut self.proto.session_lock
    }
    fn lock(&mut self, confirmation: SessionLocker) {
        self.lock_by_client(confirmation);
    }
    fn unlock(&mut self) {
        self.unlocked_by_client();
    }
    fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
        let Some(i) = Output::from_resource(&output).and_then(|o| self.output_index(&o.name()))
        else {
            return;
        };
        self.outputs[i].lock_surface = Some(surface);
        self.configure_lock_surfaces();
        self.update_focus();
        self.queue_redraw(i);
    }
    /// The locker gave up before its lock was confirmed: stay locked. The
    /// built-in lock screen takes over, so the user can still get in. A locker
    /// that dies later is noticed by `check_lock_client`.
    fn lock_destroyed(&mut self, _: &ExtSessionLockV1) {
        self.lock_client_gone();
    }
}
