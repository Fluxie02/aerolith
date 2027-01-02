//! The services thread(s). See `wm/ARCHITECTURE.md`.
//!
//! One thread per service. Each blocks on its own event sources, so nothing
//! runs while nothing changes. A panicking service is logged, reports
//! `Failed` once and stays down.

mod apps;
mod audio;
mod bluetooth;
mod brightness;
mod bus;
mod icons;
mod logind;
mod mpris;
mod network;
mod notify;
mod sys;
mod telemetry;
mod upower;

use aerolith_types::{ServiceCommand, ServiceEvent};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Own `org.freedesktop.Notifications`.
    pub notifications: bool,
    /// Directory of a fake sysfs, for tests.
    pub sysfs: Option<std::path::PathBuf>,
    pub icon_theme: Option<String>,
}

/// Where service threads deliver events. Silent once the handle is dropped.
#[derive(Clone)]
pub(crate) struct Sink {
    send: Arc<dyn Fn(ServiceEvent) + Send + Sync>,
    stopped: Arc<AtomicBool>,
}

impl Sink {
    pub(crate) fn new(send: impl Fn(ServiceEvent) + Send + Sync + 'static) -> Sink {
        Sink {
            send: Arc::new(send),
            stopped: Arc::default(),
        }
    }
    pub(crate) fn emit(&self, event: ServiceEvent) {
        if !self.stopped.load(Ordering::Relaxed) {
            (self.send)(event);
        }
    }
    pub(crate) fn failed(&self, text: impl Into<String>) {
        self.emit(ServiceEvent::Failed(text.into()));
    }
}

/// Sends a state only when it differs from the previous one. The first value
/// is always sent.
pub(crate) struct Changed<T>(Option<T>);

impl<T: Clone + PartialEq> Changed<T> {
    pub(crate) fn new() -> Self {
        Changed(None)
    }
    pub(crate) fn send(&mut self, sink: &Sink, value: T, event: impl FnOnce(T) -> ServiceEvent) {
        if self.0.as_ref() != Some(&value) {
            sink.emit(event(value.clone()));
            self.0 = Some(value);
        }
    }
    pub(crate) fn last(&self) -> Option<&T> {
        self.0.as_ref()
    }
}

fn spawn(name: &'static str, sink: &Sink, run: impl FnOnce(Sink) + Send + 'static) {
    let sink = sink.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("svc-{name}"))
        .spawn(move || {
            let inner = sink.clone();
            if catch_unwind(AssertUnwindSafe(move || run(inner))).is_err() {
                tracing::error!(service = name, "service thread panicked");
                sink.failed(format!(
                    "The {name} service crashed and is off until you log in again."
                ));
            }
        });
    if let Err(error) = spawned {
        tracing::error!(service = name, %error, "cannot start service thread");
    }
}

/// Asks rtkit to let a thread of this process run before others. Returns at
/// once; `done` is called from another thread.
pub fn raise_thread(
    thread: u64,
    nice: i32,
    done: impl FnOnce(Result<(), String>) + Send + 'static,
) {
    let ask = move || {
        let result = async_io::block_on(async {
            let conn = zbus::connection::Builder::system()?
                .method_timeout(std::time::Duration::from_secs(5))
                .build()
                .await?;
            bus::call(
                &conn,
                "org.freedesktop.RealtimeKit1",
                "/org/freedesktop/RealtimeKit1",
                "org.freedesktop.RealtimeKit1",
                "MakeThreadHighPriority",
                &(thread, nice),
            )
            .await
        });
        done(result.map(drop).map_err(|err: zbus::Error| err.to_string()));
    };
    let _ = std::thread::Builder::new().name("rtkit".into()).spawn(ask);
}

/// Handle on the main thread. Dropping it stops the services.
pub struct Services {
    stopped: Arc<AtomicBool>,
    audio: sys::Mailbox,
    brightness: sys::Mailbox,
    apps: sys::Mailbox,
    telemetry: sys::Mailbox,
    notify: Option<bus::Mailbox>,
    mpris: bus::Mailbox,
    upower: bus::Mailbox,
    network: bus::Mailbox,
    bluetooth: bus::Mailbox,
    logind: bus::Mailbox,
}

impl Services {
    /// Returns at once. `send` is called from service threads; it must not block.
    /// A service whose daemon is missing reports `None` once and waits for it
    /// to appear without polling.
    pub fn start(
        options: Options,
        send: impl Fn(ServiceEvent) + Send + Sync + 'static,
    ) -> Services {
        let sink = Sink::new(send);
        let fake = options.sysfs.is_some();
        let sysfs = options.sysfs.unwrap_or_else(|| PathBuf::from("/sys"));

        let (audio, rx) = sys::mailbox();
        spawn("audio", &sink, move |s| audio::run(rx, s));

        let (brightness, rx) = sys::mailbox();
        let root = sysfs.clone();
        spawn("brightness", &sink, move |s| {
            brightness::run(root, fake, rx, s)
        });

        let (apps, rx) = sys::mailbox();
        let theme = options.icon_theme;
        spawn("apps", &sink, move |s| apps::run(theme, rx, s));

        let (telemetry, rx) = sys::mailbox();
        spawn("telemetry", &sink, move |s| telemetry::run(sysfs, rx, s));

        let notify = options.notifications.then(|| {
            let (tx, rx) = bus::mailbox();
            spawn("notifications", &sink, move |s| notify::run(None, rx, s));
            tx
        });
        let (mpris, rx) = bus::mailbox();
        spawn("media", &sink, move |s| mpris::run(None, rx, s));
        let (upower, rx) = bus::mailbox();
        spawn("battery", &sink, move |s| upower::run(rx, s));
        let (network, rx) = bus::mailbox();
        spawn("network", &sink, move |s| network::run(rx, s));
        let (bluetooth, rx) = bus::mailbox();
        spawn("bluetooth", &sink, move |s| bluetooth::run(rx, s));
        let (logind, rx) = bus::mailbox();
        spawn("power", &sink, move |s| logind::run(rx, s));

        Services {
            stopped: sink.stopped,
            audio,
            brightness,
            apps,
            telemetry,
            notify,
            mpris,
            upower,
            network,
            bluetooth,
            logind,
        }
    }

    /// Never blocks.
    pub fn send(&self, command: ServiceCommand) {
        use ServiceCommand as C;
        match command {
            C::AdjustVolume(_)
            | C::SetVolume(_)
            | C::ToggleMute
            | C::ToggleMicMute
            | C::SetAudioOutput(_) => self.audio.send(command),
            C::AdjustBrightness(_) | C::SetBrightness(_) => self.brightness.send(command),
            C::MediaPlayPause | C::MediaNext | C::MediaPrevious => self.mpris.send(command),
            C::ToggleWifi | C::ConnectWifi(_) | C::ScanWifi(_) => self.network.send(command),
            C::ToggleBluetooth | C::ToggleBluetoothDevice(_) => self.bluetooth.send(command),
            C::Telemetry(_) => self.telemetry.send(command),
            C::NotificationAction { .. } | C::NotificationClosed { .. } => {
                if let Some(notify) = &self.notify {
                    notify.send(command);
                }
            }
            C::Suspend | C::Reboot | C::PowerOff | C::LockReady => self.logind.send(command),
        }
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.audio.stop();
        self.brightness.stop();
        self.apps.stop();
        self.telemetry.stop();
        if let Some(notify) = &self.notify {
            notify.stop();
        }
        for mailbox in [
            &self.mpris,
            &self.upower,
            &self.network,
            &self.bluetooth,
            &self.logind,
        ] {
            mailbox.stop();
        }
    }
}

#[cfg(test)]
mod tests;
