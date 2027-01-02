//! Battery from UPower's DisplayDevice.

use crate::bus::{self, Inbox, Input, Kind, Props};
use crate::{Changed, Sink};
use aerolith_types::{Battery, ServiceEvent};
use std::time::Duration;

const NAME: &str = "org.freedesktop.UPower";
const DEVICE: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(inbox, sink));
}

fn battery(p: &Props) -> Option<Battery> {
    // Type 2 is a battery.
    if bus::b(p, "IsPresent") != Some(true) || bus::u(p, "Type") != Some(2) {
        return None;
    }
    let percent = bus::d(p, "Percentage")?.clamp(0.0, 100.0).round() as u32;
    let state = bus::u(p, "State").unwrap_or(0);
    // 1 charging, 4 full, 5 pending charge: on external power.
    let charging = matches!(state, 1 | 4 | 5);
    let seconds = match state {
        1 => bus::x(p, "TimeToFull"),
        2 => bus::x(p, "TimeToEmpty"),
        _ => None,
    };
    Some(Battery {
        percent,
        charging,
        minutes_left: seconds.filter(|&s| s > 0).map(|s| (s / 60) as u32),
    })
}

async fn serve(inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let rules = [
        "type='signal',sender='org.freedesktop.UPower',interface='org.freedesktop.DBus.Properties',path='/org/freedesktop/UPower/devices/DisplayDevice'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.UPower'",
    ];
    let conn = loop {
        match bus::connect(Kind::System, None, Duration::from_secs(10), &rules, &inbox).await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::debug!(%error, "no system bus for UPower");
                state.send(&sink, None, ServiceEvent::Battery);
                if !bus::unreachable(&inbox, "The battery service", &sink).await {
                    return;
                }
            }
        }
    };
    // UPower is activatable; ask once. Errors just mean it is not installed.
    let _ = bus::call(
        &conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "StartServiceByName",
        &(NAME, 0u32),
    )
    .await;
    loop {
        let value = if bus::has_owner(&conn, NAME).await {
            bus::get_all(&conn, NAME, DEVICE, "org.freedesktop.UPower.Device")
                .await
                .ok()
                .and_then(|p| battery(&p))
        } else {
            None
        };
        state.send(&sink, value, ServiceEvent::Battery);
        match inbox.next().await {
            Input::Stop => return,
            Input::Lost => break,
            Input::Signal(_) | Input::Command(_) => {}
        }
    }
    state.send(&sink, None, ServiceEvent::Battery);
}
