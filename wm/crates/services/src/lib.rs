//! The services thread(s). See `wm/ARCHITECTURE.md`.

use aerolith_types::{ServiceCommand, ServiceEvent};

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Own `org.freedesktop.Notifications`.
    pub notifications: bool,
    /// Directory of a fake sysfs, for tests.
    pub sysfs: Option<std::path::PathBuf>,
    pub icon_theme: Option<String>,
}

/// Handle on the main thread. Dropping it stops the services.
pub struct Services {
    _p: (),
}

#[allow(unused_variables)]
impl Services {
    /// Returns at once. `send` is called from service threads; it must not block.
    /// A service whose daemon is missing reports `None` once and waits for it
    /// to appear without polling.
    pub fn start(options: Options, send: impl Fn(ServiceEvent) + Send + Sync + 'static) -> Services {
        todo!()
    }
    /// Never blocks.
    pub fn send(&self, command: ServiceCommand) {
        todo!()
    }
}
