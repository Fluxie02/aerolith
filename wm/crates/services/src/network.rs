//! NetworkManager: connectivity, access points, connecting and scanning.

use crate::bus::{self, Inbox, Input, Kind, Props};
use crate::{Changed, Sink};
use aerolith_types::{Network, ServiceCommand, ServiceEvent, WifiNetwork};
use std::cmp::Reverse;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Message};

const NAME: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const SCAN_EVERY: Duration = Duration::from_secs(12);
/// The properties `read` uses and the lists it walks.
const READ: [&str; 11] = [
    "WirelessEnabled",
    "Devices",
    "State",
    "DeviceType",
    "ActiveAccessPoint",
    "AccessPoints",
    "Ssid",
    "Strength",
    "Flags",
    "WpaFlags",
    "RsnFlags",
];

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(inbox, sink));
}

struct AccessPoint {
    path: OwnedObjectPath,
    net: WifiNetwork,
}

#[derive(Default)]
struct View {
    wifi_device: Option<OwnedObjectPath>,
    aps: Vec<AccessPoint>,
}

/// One entry per name, strongest first; the active one keeps its place.
fn dedupe(mut aps: Vec<AccessPoint>) -> Vec<AccessPoint> {
    aps.sort_by_key(|a| (!a.net.active, Reverse(a.net.signal)));
    let mut seen = std::collections::HashSet::new();
    aps.retain(|ap| seen.insert(ap.net.ssid.clone()));
    aps.sort_by(|a, b| (b.net.signal, &a.net.ssid).cmp(&(a.net.signal, &b.net.ssid)));
    aps
}

/// Saved Wi-Fi connections by SSID.
async fn saved(conn: &Connection) -> HashMap<String, OwnedObjectPath> {
    let iface = "org.freedesktop.NetworkManager.Settings";
    let connections = bus::call(conn, NAME, SETTINGS, iface, "ListConnections", &())
        .await
        .and_then(|r| r.body().deserialize::<Vec<OwnedObjectPath>>())
        .unwrap_or_default();
    let mut out = HashMap::new();
    for path in connections {
        let settings = bus::call(
            conn,
            NAME,
            &path,
            "org.freedesktop.NetworkManager.Settings.Connection",
            "GetSettings",
            &(),
        )
        .await
        .and_then(|r| r.body().deserialize::<HashMap<String, Props>>());
        let Ok(settings) = settings else { continue };
        if let Some(ssid) = settings
            .get("802-11-wireless")
            .and_then(|w| bus::owned::<Vec<u8>>(w, "ssid"))
        {
            out.insert(String::from_utf8_lossy(&ssid).into_owned(), path);
        }
    }
    out
}

/// A property holding a list of objects.
fn objects(props: &Props, key: &str) -> Vec<OwnedObjectPath> {
    bus::owned(props, key).unwrap_or_default()
}

async fn read(
    conn: &Connection,
    known: &HashMap<String, OwnedObjectPath>,
) -> (Option<Network>, View) {
    if !bus::has_owner(conn, NAME).await {
        return Default::default();
    }
    let Ok(root) = bus::get_all(conn, NAME, ROOT, NAME).await else {
        return Default::default();
    };
    let mut view = View::default();
    let mut net = Network::default();
    let mut active_ap = None;
    let mut access_points = Vec::new();
    for device in objects(&root, "Devices") {
        let Ok(props) = bus::get_all(conn, NAME, &device, DEVICE).await else {
            continue;
        };
        let activated = bus::get(&props, "State") == Some(100u32);
        match bus::get::<u32>(&props, "DeviceType") {
            Some(1) => net.wired |= activated,
            Some(2) if view.wifi_device.is_none() || activated => {
                let Ok(wifi) = bus::get_all(conn, NAME, &device, WIRELESS).await else {
                    continue;
                };
                active_ap =
                    bus::owned::<OwnedObjectPath>(&wifi, "ActiveAccessPoint").filter(|_| activated);
                access_points = objects(&wifi, "AccessPoints");
                view.wifi_device = Some(device);
            }
            _ => {}
        }
    }
    if view.wifi_device.is_some() {
        net.wifi_enabled = Some(bus::get(&root, "WirelessEnabled") == Some(true));
        let mut aps = Vec::new();
        for path in access_points {
            let iface = "org.freedesktop.NetworkManager.AccessPoint";
            let Ok(p) = bus::get_all(conn, NAME, &path, iface).await else {
                continue;
            };
            let Some(ssid) = bus::owned::<Vec<u8>>(&p, "Ssid") else {
                continue;
            };
            let ssid = String::from_utf8_lossy(&ssid).into_owned();
            if ssid.is_empty() {
                continue;
            }
            let flags = |key| bus::get::<u32>(&p, key).unwrap_or(0);
            let secured = flags("Flags") & 1 != 0 || flags("WpaFlags") | flags("RsnFlags") != 0;
            let active = active_ap.as_ref() == Some(&path);
            aps.push(AccessPoint {
                net: WifiNetwork {
                    signal: u32::from(bus::get::<u8>(&p, "Strength").unwrap_or(0)),
                    known: known.contains_key(&ssid),
                    secured,
                    active,
                    ssid,
                },
                path,
            });
        }
        view.aps = dedupe(aps);
        if let Some(ap) = view.aps.iter().find(|a| a.net.active) {
            net.ssid = Some(ap.net.ssid.clone());
            net.signal = Some(ap.net.signal);
        }
        net.networks = view.aps.iter().map(|a| a.net.clone()).collect();
    }
    (Some(net), view)
}

fn needs_password(ssid: &str) -> String {
    format!("Could not connect to {ssid}: it needs a password. Use nmtui once.")
}

async fn activate(
    conn: &Connection,
    view: &View,
    known: &HashMap<String, OwnedObjectPath>,
    ssid: &str,
) -> Result<(), String> {
    let device = view
        .wifi_device
        .as_ref()
        .ok_or("There is no Wi-Fi adapter.")?;
    let ap = view
        .aps
        .iter()
        .find(|a| a.net.ssid == ssid)
        .ok_or_else(|| format!("{ssid} is no longer in range."))?;
    let saved = known.get(ssid);
    if saved.is_none() && ap.net.secured {
        return Err(needs_password(ssid));
    }
    let result = if let Some(saved) = saved {
        let body = (saved, device, &ap.path);
        bus::call(conn, NAME, ROOT, NAME, "ActivateConnection", &body).await
    } else {
        let settings: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
        let body = (settings, device, &ap.path);
        bus::call(conn, NAME, ROOT, NAME, "AddAndActivateConnection", &body).await
    };
    result.map(drop).map_err(|error| {
        tracing::warn!(%error, "Wi-Fi activation failed");
        format!("Could not connect to {ssid}.")
    })
}

/// New state and reason of a `Device.StateChanged` signal.
fn device_state(message: &Message) -> Option<(u32, u32)> {
    let header = message.header();
    if header.interface()?.as_str() != DEVICE || header.member()?.as_str() != "StateChanged" {
        return None;
    }
    let (new, _old, reason): (u32, u32, u32) = message.body().deserialize().ok()?;
    Some((new, reason))
}

async fn scan(conn: &Connection, device: Option<&OwnedObjectPath>) {
    if let Some(device) = device {
        let options: HashMap<&str, OwnedValue> = HashMap::new();
        // Refused when a scan ran moments ago; that is fine.
        if let Err(error) =
            bus::call(conn, NAME, device, WIRELESS, "RequestScan", &(options,)).await
        {
            tracing::debug!(%error, "scan refused");
        }
    }
}

async fn serve(inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let rules = [
        "type='signal',sender='org.freedesktop.NetworkManager'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.NetworkManager'",
    ];
    let timeout = Duration::from_secs(15);
    let what = "Network control";
    let offline = || state.send(&sink, None, ServiceEvent::Network);
    let Some(conn) = bus::reach(Kind::System, timeout, &rules, &inbox, &sink, what, offline).await
    else {
        return;
    };
    let mut known = if bus::has_owner(&conn, NAME).await {
        saved(&conn).await
    } else {
        HashMap::new()
    };
    let (first, mut current) = read(&conn, &known).await;
    state.send(&sink, first, ServiceEvent::Network);

    let mut dirty: Option<Instant> = None;
    let mut reload_known = false;
    let mut next_scan: Option<Instant> = None;
    let mut joining: Option<String> = None;
    loop {
        let deadline = dirty.into_iter().chain(next_scan).min();
        let input = inbox.next_until(deadline).await;
        let now = Instant::now();
        if next_scan.is_some_and(|t| t <= now) {
            scan(&conn, current.wifi_device.as_ref()).await;
            next_scan = Some(now + SCAN_EVERY);
        }
        if dirty.is_some_and(|t| t <= now) {
            dirty = None;
            if std::mem::take(&mut reload_known) {
                known = saved(&conn).await;
            }
            let (new, view) = read(&conn, &known).await;
            current = view;
            state.send(&sink, new, ServiceEvent::Network);
        }
        match input {
            None => {}
            Some(Input::Signal(message)) => {
                let wifi = current.wifi_device.as_ref().map(|d| d.as_str());
                if let Some((new @ (100 | 120), reason)) = device_state(&message)
                    && message.header().path().map(|p| p.as_str()) == wifi
                    && let Some(ssid) = joining.take()
                    && new == 120
                {
                    // Reason 7: secrets were required but not provided.
                    sink.failed(if reason == 7 {
                        needs_password(&ssid)
                    } else {
                        format!("Could not connect to {ssid}.")
                    });
                }
                let header = message.header();
                let path = header.path().map(|p| p.as_str()).unwrap_or_default();
                let settings = path.starts_with(SETTINGS);
                // Most signals are statistics and timestamps nothing here shows.
                if settings || bus::touches(&message, &READ) {
                    reload_known |= settings
                        || header
                            .member()
                            .is_some_and(|m| m.as_str() == "NameOwnerChanged");
                    dirty.get_or_insert(now + Duration::from_millis(500));
                }
            }
            Some(Input::Command(command)) => match command {
                ServiceCommand::ToggleWifi => {
                    let last = state.last().and_then(Option::as_ref);
                    let enabled = last.and_then(|s| s.wifi_enabled);
                    let Some(enabled) = enabled else {
                        sink.failed("There is no Wi-Fi adapter to switch.");
                        continue;
                    };
                    let value = Value::from(!enabled);
                    if let Err(error) =
                        bus::set_property(&conn, NAME, ROOT, NAME, "WirelessEnabled", value).await
                    {
                        tracing::warn!(%error, "cannot switch Wi-Fi");
                        sink.failed("Could not switch Wi-Fi. You may not be allowed to.");
                    }
                }
                ServiceCommand::ConnectWifi(ssid) => {
                    match activate(&conn, &current, &known, &ssid).await {
                        Ok(()) => joining = Some(ssid),
                        Err(text) => sink.failed(text),
                    }
                }
                ServiceCommand::ScanWifi(on) => {
                    next_scan = on.then(Instant::now);
                }
                _ => {}
            },
            Some(Input::Lost) => break,
            Some(Input::Stop) => return,
        }
    }
    state.send(&sink, None, ServiceEvent::Network);
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::ObjectPath;

    #[test]
    fn keeps_the_active_access_point_and_sorts_by_signal() {
        let ap = |ssid: &str, signal, active| AccessPoint {
            path: ObjectPath::try_from(format!("/{ssid}{signal}"))
                .expect("path")
                .into(),
            net: WifiNetwork {
                ssid: ssid.into(),
                signal,
                secured: true,
                known: false,
                active,
            },
        };
        let out = dedupe(vec![
            ap("home", 90, false),
            ap("home", 40, true),
            ap("cafe", 60, false),
        ]);
        let got: Vec<_> = out.iter().map(|a| a.path.as_str()).collect();
        assert_eq!(got, ["/cafe60", "/home40"]);
    }
}
