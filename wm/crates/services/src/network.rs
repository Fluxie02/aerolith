//! NetworkManager: connectivity, access points, connecting and scanning.

use crate::bus::{self, Inbox, Input, Kind, Props};
use crate::{Changed, Sink};
use aerolith_types::{Network, ServiceCommand, ServiceEvent, WifiNetwork};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{Connection, Message};

const NAME: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const SCAN_EVERY: Duration = Duration::from_secs(12);

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(inbox, sink));
}

struct AccessPoint {
    path: String,
    net: WifiNetwork,
}

#[derive(Default)]
struct View {
    state: Option<Network>,
    wifi_device: Option<String>,
    aps: Vec<AccessPoint>,
}

/// One entry per name, strongest first; the active one keeps its place.
fn dedupe(mut aps: Vec<AccessPoint>) -> Vec<AccessPoint> {
    aps.sort_by(|a, b| {
        (!a.net.active, u32::MAX - a.net.signal).cmp(&(!b.net.active, u32::MAX - b.net.signal))
    });
    let mut seen = std::collections::HashSet::new();
    aps.retain(|ap| seen.insert(ap.net.ssid.clone()));
    aps.sort_by(|a, b| {
        (u32::MAX - a.net.signal, &a.net.ssid).cmp(&(u32::MAX - b.net.signal, &b.net.ssid))
    });
    aps
}

async fn paths(conn: &Connection, path: &str, iface: &str, method: &str) -> Vec<String> {
    bus::call(conn, NAME, path, iface, method, &())
        .await
        .and_then(|r| r.body().deserialize::<Vec<OwnedObjectPath>>())
        .map(|v| v.iter().map(|p| p.as_str().to_string()).collect())
        .unwrap_or_default()
}

/// Saved Wi-Fi connections by SSID.
async fn saved(conn: &Connection) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for path in paths(
        conn,
        SETTINGS,
        "org.freedesktop.NetworkManager.Settings",
        "ListConnections",
    )
    .await
    {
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

async fn read(conn: &Connection, known: &HashMap<String, String>) -> View {
    if !bus::has_owner(conn, NAME).await {
        return View::default();
    }
    let Ok(root) = bus::get_all(conn, NAME, ROOT, NAME).await else {
        return View::default();
    };
    let mut view = View::default();
    let mut net = Network::default();
    let mut active_ap = None;
    for device in paths(conn, ROOT, NAME, "GetDevices").await {
        let Ok(props) = bus::get_all(conn, NAME, &device, DEVICE).await else {
            continue;
        };
        let activated = bus::u(&props, "State") == Some(100);
        match bus::u(&props, "DeviceType") {
            Some(1) => net.wired |= activated,
            Some(2) if view.wifi_device.is_none() || activated => {
                let Ok(wifi) = bus::get_all(conn, NAME, &device, WIRELESS).await else {
                    continue;
                };
                active_ap = bus::path(&wifi, "ActiveAccessPoint").filter(|_| activated);
                view.wifi_device = Some(device);
            }
            _ => {}
        }
    }
    if let Some(device) = &view.wifi_device {
        let enabled = bus::b(&root, "WirelessEnabled") == Some(true);
        net.wifi_enabled = Some(enabled);
        let mut aps = Vec::new();
        for path in paths(conn, device, WIRELESS, "GetAllAccessPoints").await {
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
            let secured = bus::u(&p, "Flags").unwrap_or(0) & 1 != 0
                || bus::u(&p, "WpaFlags").unwrap_or(0) != 0
                || bus::u(&p, "RsnFlags").unwrap_or(0) != 0;
            let active = active_ap.as_deref() == Some(path.as_str());
            aps.push(AccessPoint {
                net: WifiNetwork {
                    signal: u32::from(bus::y(&p, "Strength").unwrap_or(0)),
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
    view.state = Some(net);
    view
}

fn needs_password(ssid: &str) -> String {
    format!("Could not connect to {ssid}: it needs a password. Use nmtui once.")
}

fn object(path: &str) -> zbus::Result<ObjectPath<'_>> {
    ObjectPath::try_from(path).map_err(zbus::Error::from)
}

async fn activate(
    conn: &Connection,
    view: &View,
    known: &HashMap<String, String>,
    ssid: &str,
) -> Result<(), String> {
    let failed = || format!("Could not connect to {ssid}.");
    let device = view
        .wifi_device
        .as_deref()
        .ok_or("There is no Wi-Fi adapter.")?;
    let ap = view
        .aps
        .iter()
        .find(|a| a.net.ssid == ssid)
        .ok_or_else(|| format!("{ssid} is no longer in range."))?;
    let attempt = async {
        let (device, ap_path) = (object(device)?, object(&ap.path)?);
        if let Some(saved) = known.get(ssid) {
            let body = (object(saved)?, device, ap_path);
            bus::call(conn, NAME, ROOT, NAME, "ActivateConnection", &body).await?;
        } else {
            let settings: HashMap<&str, HashMap<&str, Value>> = HashMap::new();
            let body = (settings, device, ap_path);
            bus::call(conn, NAME, ROOT, NAME, "AddAndActivateConnection", &body).await?;
        }
        zbus::Result::Ok(())
    };
    if !known.contains_key(ssid) && ap.net.secured {
        return Err(needs_password(ssid));
    }
    attempt.await.map_err(|error| {
        tracing::warn!(%error, "Wi-Fi activation failed");
        failed()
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

async fn scan(conn: &Connection, device: Option<&str>) {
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
    let conn = loop {
        match bus::connect(Kind::System, None, Duration::from_secs(15), &rules, &inbox).await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::debug!(%error, "no system bus for NetworkManager");
                state.send(&sink, None, ServiceEvent::Network);
                if !bus::unreachable(&inbox, "Network control", &sink).await {
                    return;
                }
            }
        }
    };
    let mut known = if bus::has_owner(&conn, NAME).await {
        saved(&conn).await
    } else {
        HashMap::new()
    };
    let mut current = read(&conn, &known).await;
    state.send(&sink, current.state.clone(), ServiceEvent::Network);

    let mut dirty: Option<Instant> = None;
    let mut reload_known = false;
    let mut next_scan: Option<Instant> = None;
    let mut joining: Option<String> = None;
    loop {
        let deadline = dirty.into_iter().chain(next_scan).min();
        let input = inbox.next_until(deadline).await;
        let now = Instant::now();
        if next_scan.is_some_and(|t| t <= now) {
            scan(&conn, current.wifi_device.as_deref()).await;
            next_scan = Some(now + SCAN_EVERY);
        }
        if dirty.is_some_and(|t| t <= now) {
            dirty = None;
            if std::mem::take(&mut reload_known) {
                known = saved(&conn).await;
            }
            current = read(&conn, &known).await;
            state.send(&sink, current.state.clone(), ServiceEvent::Network);
        }
        match input {
            None => {}
            Some(Input::Signal(message)) => {
                if let Some((new, reason)) = device_state(&message)
                    && let Some(ssid) = &joining
                {
                    if new == 100 {
                        joining = None;
                    } else if new == 120 {
                        // Reason 7: secrets were required but not provided.
                        sink.failed(if reason == 7 {
                            needs_password(ssid)
                        } else {
                            format!("Could not connect to {ssid}.")
                        });
                        joining = None;
                    }
                }
                let header = message.header();
                let path = header.path().map(|p| p.as_str()).unwrap_or_default();
                reload_known |=
                    path.starts_with(SETTINGS) || bus::member(&message) == "NameOwnerChanged";
                dirty.get_or_insert(now + Duration::from_millis(500));
            }
            Some(Input::Command(command)) => match command {
                ServiceCommand::ToggleWifi => {
                    let enabled = current.state.as_ref().and_then(|s| s.wifi_enabled);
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

    #[test]
    fn keeps_the_active_access_point_and_sorts_by_signal() {
        let ap = |ssid: &str, signal, active| AccessPoint {
            path: format!("/{ssid}{signal}"),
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
