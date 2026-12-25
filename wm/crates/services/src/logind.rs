//! logind: power actions, the sleep delay inhibitor and the Lock signal.

use crate::Sink;
use crate::bus::{self, Inbox, Input, Kind};
use aerolith_types::{ServiceCommand, ServiceEvent};
use std::time::Duration;
use zbus::Connection;
use zbus::zvariant::{OwnedFd, OwnedObjectPath};

const NAME: &str = "org.freedesktop.login1";
const ROOT: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";

pub(crate) fn run(inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(inbox, sink));
}

async fn inhibit(conn: &Connection) -> Option<OwnedFd> {
    let body = ("sleep", "AEROLITH", "Lock the screen before sleep", "delay");
    bus::call(conn, NAME, ROOT, MANAGER, "Inhibit", &body)
        .await
        .and_then(|r| r.body().deserialize())
        .inspect_err(|error| tracing::debug!(%error, "no sleep inhibitor"))
        .ok()
}

async fn session(conn: &Connection) -> Option<String> {
    let reply = match std::env::var("XDG_SESSION_ID") {
        Ok(id) => bus::call(conn, NAME, ROOT, MANAGER, "GetSession", &(id,)).await,
        Err(_) => {
            let pid = std::process::id();
            bus::call(conn, NAME, ROOT, MANAGER, "GetSessionByPID", &(pid,)).await
        }
    };
    reply
        .and_then(|r| r.body().deserialize::<OwnedObjectPath>())
        .map(|p| p.as_str().to_string())
        .ok()
}

async fn power(conn: &Connection, method: &str, what: &str, sink: &Sink) {
    // interactive=false: never open a password prompt nobody can see.
    if let Err(error) = bus::call(conn, NAME, ROOT, MANAGER, method, &(false,)).await {
        tracing::warn!(%error, "logind {method} failed");
        sink.failed(format!(
            "Could not {what}: the system refused. Another program or user may be blocking it."
        ));
    }
}

async fn serve(inbox: Inbox, sink: Sink) {
    let rules = [
        "type='signal',sender='org.freedesktop.login1',interface='org.freedesktop.login1.Manager',member='PrepareForSleep'",
        "type='signal',sender='org.freedesktop.login1',interface='org.freedesktop.login1.Session',member='Lock'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='org.freedesktop.login1'",
    ];
    let conn = loop {
        match bus::connect(Kind::System, None, Duration::from_secs(10), &rules, &inbox).await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::debug!(%error, "no system bus for logind");
                if !bus::unreachable(&inbox, "Power control", &sink).await {
                    return;
                }
            }
        }
    };
    let mut own = None;
    let mut inhibitor = None;
    if bus::has_owner(&conn, NAME).await {
        own = session(&conn).await;
        inhibitor = inhibit(&conn).await;
    }
    let mut sleeping = false;
    loop {
        match inbox.next().await {
            Input::Signal(message) => match bus::member(&message).as_str() {
                "PrepareForSleep" => {
                    let Ok(start) = message.body().deserialize::<bool>() else {
                        continue;
                    };
                    sleeping = start;
                    if !start && inhibitor.is_none() {
                        inhibitor = inhibit(&conn).await;
                    }
                    sink.emit(ServiceEvent::Sleep(start));
                }
                "Lock" => {
                    let header = message.header();
                    let path = header.path().map(|p| p.as_str());
                    // Without a known session (tests, nested) accept any.
                    if own.is_none() || path == own.as_deref() {
                        sink.emit(ServiceEvent::LockSession);
                    }
                }
                "NameOwnerChanged" => {
                    inhibitor = None;
                    if bus::has_owner(&conn, NAME).await {
                        own = session(&conn).await;
                        inhibitor = inhibit(&conn).await;
                    }
                }
                _ => {}
            },
            Input::Command(command) => match command {
                ServiceCommand::Suspend => power(&conn, "Suspend", "suspend", &sink).await,
                ServiceCommand::Reboot => power(&conn, "Reboot", "restart", &sink).await,
                ServiceCommand::PowerOff => power(&conn, "PowerOff", "shut down", &sink).await,
                // A lock while awake must not give the delay away.
                ServiceCommand::LockReady if sleeping => inhibitor = None,
                _ => {}
            },
            Input::Lost => return,
            Input::Stop => return,
        }
    }
}
