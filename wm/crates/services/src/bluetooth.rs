//! BlueZ: adapter power and paired devices.

use crate::bus::{self, Inbox, Input, Kind, Props};
use crate::{Changed, Sink};
use aerolith_types::{Bluetooth, BluetoothDevice, ServiceCommand, ServiceEvent};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

const NAME: &str = "org.bluez";
type Objects = HashMap<OwnedObjectPath, HashMap<String, Props>>;

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(inbox, sink));
}

/// The properties `view` reads.
const READ: [&str; 6] = [
    "Powered",
    "Paired",
    "Connected",
    "Address",
    "Alias",
    "Percentage",
];

/// Where to send commands.
#[derive(Default)]
struct View {
    adapters: Vec<OwnedObjectPath>,
    /// Object paths of the paired devices by address.
    paths: HashMap<String, OwnedObjectPath>,
}

fn view(objects: Objects) -> (Option<Bluetooth>, View) {
    let mut view = View::default();
    let mut enabled = false;
    let mut devices = Vec::new();
    for (path, interfaces) in objects {
        if let Some(adapter) = interfaces.get("org.bluez.Adapter1") {
            view.adapters.push(path.clone());
            enabled |= bus::get(adapter, "Powered") == Some(true);
        }
        let Some(device) = interfaces.get("org.bluez.Device1") else {
            continue;
        };
        if bus::get(device, "Paired") != Some(true) {
            continue;
        }
        let Some(address) = bus::get::<&str>(device, "Address") else {
            continue;
        };
        view.paths.insert(address.to_string(), path);
        devices.push(BluetoothDevice {
            name: bus::get(device, "Alias").unwrap_or(address).to_string(),
            battery: interfaces
                .get("org.bluez.Battery1")
                .and_then(|p| bus::get::<u8>(p, "Percentage"))
                .map(u32::from),
            connected: bus::get(device, "Connected") == Some(true),
            address: address.to_string(),
        });
    }
    devices.sort_by(|a, b| {
        (!a.connected, &a.name, &a.address).cmp(&(!b.connected, &b.name, &b.address))
    });
    let state = (!view.adapters.is_empty()).then_some(Bluetooth { enabled, devices });
    (state, view)
}

async fn read(conn: &Connection) -> (Option<Bluetooth>, View) {
    if !bus::has_owner(conn, NAME).await {
        return Default::default();
    }
    bus::call(
        conn,
        NAME,
        "/",
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
        &(),
    )
    .await
    .and_then(|r| r.body().deserialize::<Objects>())
    .map(view)
    .unwrap_or_default()
}

fn command(
    conn: &Connection,
    state: Option<&Bluetooth>,
    current: &View,
    command: ServiceCommand,
    sink: &Sink,
) {
    match command {
        ServiceCommand::ToggleBluetooth => {
            let Some(state) = state else {
                return sink.failed("There is no Bluetooth adapter to switch.");
            };
            let on = !state.enabled;
            for adapter in &current.adapters {
                let (c, adapter, sink) = (conn.clone(), adapter.clone(), sink.clone());
                // Spawned: powering and connecting can take many seconds.
                conn.executor()
                    .spawn(
                        async move {
                            let result = bus::set_property(
                                &c,
                                NAME,
                                &adapter,
                                "org.bluez.Adapter1",
                                "Powered",
                                Value::from(on),
                            )
                            .await;
                            if let Err(error) = result {
                                tracing::warn!(%error, "cannot switch Bluetooth");
                                sink.failed("Could not switch Bluetooth. It may be blocked by a hardware switch or rfkill.");
                            }
                        },
                        "bluetooth-power",
                    )
                    .detach();
            }
        }
        ServiceCommand::ToggleBluetoothDevice(address) => {
            let device = state
                .into_iter()
                .flat_map(|s| &s.devices)
                .find(|d| d.address == address);
            let (Some(device), Some(path)) = (device, current.paths.get(&address)) else {
                return sink.failed("That Bluetooth device is no longer paired.");
            };
            let (connected, name) = (device.connected, device.name.clone());
            let (c, path, sink) = (conn.clone(), path.clone(), sink.clone());
            conn.executor()
                .spawn(
                    async move {
                        let method = if connected { "Disconnect" } else { "Connect" };
                        let result =
                            bus::call(&c, NAME, &path, "org.bluez.Device1", method, &()).await;
                        if let Err(error) = result {
                            tracing::warn!(%error, "Bluetooth {method} failed");
                            sink.failed(format!(
                                "Could not {} {name}. Check that it is on and nearby.",
                                method.to_lowercase()
                            ));
                        }
                    },
                    "bluetooth-device",
                )
                .detach();
        }
        _ => {}
    }
}

async fn serve(inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let rules = [
        "type='signal',sender='org.bluez'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.bluez'",
    ];
    let timeout = Duration::from_secs(30);
    let what = "Bluetooth";
    let offline = || state.send(&sink, None, ServiceEvent::Bluetooth);
    let Some(conn) = bus::reach(Kind::System, timeout, &rules, &inbox, &sink, what, offline).await
    else {
        return;
    };
    let (first, mut current) = read(&conn).await;
    state.send(&sink, first, ServiceEvent::Bluetooth);
    let mut dirty: Option<Instant> = None;
    loop {
        match inbox.next_until(dirty).await {
            None => {
                dirty = None;
                let (new, view) = read(&conn).await;
                current = view;
                state.send(&sink, new, ServiceEvent::Bluetooth);
            }
            // Discovery reports signal strength many times a second.
            Some(Input::Signal(message)) => {
                if bus::touches(&message, &READ) {
                    dirty.get_or_insert_with(|| Instant::now() + Duration::from_millis(100));
                }
            }
            Some(Input::Command(c)) => {
                let last = state.last().and_then(Option::as_ref);
                command(&conn, last, &current, c, &sink);
            }
            Some(Input::Lost) => break,
            Some(Input::Stop) => return,
        }
    }
    state.send(&sink, None, ServiceEvent::Bluetooth);
}
