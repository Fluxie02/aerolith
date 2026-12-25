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

#[derive(Default)]
struct View {
    state: Option<Bluetooth>,
    adapters: Vec<String>,
    /// Address, object path, connected.
    paths: Vec<(String, String, bool)>,
}

fn view(objects: &Objects) -> View {
    let mut view = View::default();
    let mut enabled = false;
    let mut devices = Vec::new();
    for (path, interfaces) in objects {
        if let Some(adapter) = interfaces.get("org.bluez.Adapter1") {
            view.adapters.push(path.as_str().to_string());
            enabled |= bus::b(adapter, "Powered") == Some(true);
        }
        let Some(device) = interfaces.get("org.bluez.Device1") else {
            continue;
        };
        if bus::b(device, "Paired") != Some(true) {
            continue;
        }
        let Some(address) = bus::s(device, "Address") else {
            continue;
        };
        let connected = bus::b(device, "Connected") == Some(true);
        view.paths
            .push((address.clone(), path.as_str().to_string(), connected));
        devices.push(BluetoothDevice {
            name: bus::s(device, "Alias").unwrap_or_else(|| address.clone()),
            battery: interfaces
                .get("org.bluez.Battery1")
                .and_then(|p| bus::y(p, "Percentage"))
                .map(u32::from),
            connected,
            address,
        });
    }
    devices.sort_by(|a, b| {
        (!a.connected, &a.name, &a.address).cmp(&(!b.connected, &b.name, &b.address))
    });
    view.state = (!view.adapters.is_empty()).then_some(Bluetooth { enabled, devices });
    view
}

async fn read(conn: &Connection) -> View {
    if !bus::has_owner(conn, NAME).await {
        return View::default();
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
    .map(|o| view(&o))
    .unwrap_or_default()
}

fn command(conn: &Connection, current: &View, command: ServiceCommand, sink: &Sink) {
    match command {
        ServiceCommand::ToggleBluetooth => {
            let Some(state) = &current.state else {
                return sink.failed("There is no Bluetooth adapter to switch.");
            };
            let on = !state.enabled;
            for adapter in current.adapters.clone() {
                let (c, sink) = (conn.clone(), sink.clone());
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
            let Some((_, path, connected)) = current.paths.iter().find(|d| d.0 == address).cloned()
            else {
                return sink.failed("That Bluetooth device is no longer paired.");
            };
            let name = current
                .state
                .iter()
                .flat_map(|s| &s.devices)
                .find(|d| d.address == address)
                .map_or_else(|| address.clone(), |d| d.name.clone());
            let (c, sink) = (conn.clone(), sink.clone());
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
    let conn = loop {
        match bus::connect(Kind::System, None, Duration::from_secs(30), &rules, &inbox).await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::debug!(%error, "no system bus for BlueZ");
                state.send(&sink, None, ServiceEvent::Bluetooth);
                if !bus::unreachable(&inbox, "Bluetooth", &sink).await {
                    return;
                }
            }
        }
    };
    let mut current = read(&conn).await;
    state.send(&sink, current.state.clone(), ServiceEvent::Bluetooth);
    let mut dirty: Option<Instant> = None;
    loop {
        match inbox.next_until(dirty).await {
            None => {
                dirty = None;
                current = read(&conn).await;
                state.send(&sink, current.state.clone(), ServiceEvent::Bluetooth);
            }
            Some(Input::Signal(_)) => {
                dirty.get_or_insert_with(|| Instant::now() + Duration::from_millis(100));
            }
            Some(Input::Command(c)) => command(&conn, &current, c, &sink),
            Some(Input::Lost) => break,
            Some(Input::Stop) => return,
        }
    }
    state.send(&sink, None, ServiceEvent::Bluetooth);
}
