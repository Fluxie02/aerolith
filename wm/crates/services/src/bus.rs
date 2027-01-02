//! D-Bus plumbing shared by the bus services. Each service thread runs one
//! future that waits on a single channel fed by commands and signals.

use aerolith_types::ServiceCommand;
use futures_lite::StreamExt;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::zvariant::{DynamicType, OwnedValue, Value};
use zbus::{Connection, Message, MessageStream};

pub(crate) type Props = HashMap<String, OwnedValue>;

pub(crate) enum Input {
    Command(ServiceCommand),
    Signal(Message),
    /// The bus connection is gone.
    Lost,
    Stop,
}

pub(crate) struct Mailbox(async_channel::Sender<Input>);

impl Mailbox {
    pub(crate) fn send(&self, command: ServiceCommand) {
        // Unbounded: fails only when the service is gone.
        let _ = self.0.try_send(Input::Command(command));
    }
    pub(crate) fn stop(&self) {
        let _ = self.0.try_send(Input::Stop);
    }
}

#[derive(Clone)]
pub(crate) struct Inbox {
    tx: async_channel::Sender<Input>,
    rx: async_channel::Receiver<Input>,
}

pub(crate) fn mailbox() -> (Mailbox, Inbox) {
    let (tx, rx) = async_channel::unbounded();
    (Mailbox(tx.clone()), Inbox { tx, rx })
}

impl Inbox {
    pub(crate) async fn next(&self) -> Input {
        self.rx.recv().await.unwrap_or(Input::Stop)
    }
    /// `None` when `deadline` passed first.
    pub(crate) async fn next_until(&self, deadline: Option<Instant>) -> Option<Input> {
        let Some(deadline) = deadline else {
            return Some(self.next().await);
        };
        futures_lite::future::or(async { Some(self.next().await) }, async {
            async_io::Timer::at(deadline).await;
            None
        })
        .await
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Kind<'a> {
    Session,
    System,
    /// A bus at this address, for tests.
    At(&'a str),
}

/// Connect to a bus and forward the signals matching `rules` into `inbox`.
pub(crate) async fn connect(
    kind: Kind<'_>,
    timeout: Duration,
    rules: &[&str],
    inbox: &Inbox,
) -> zbus::Result<Connection> {
    let builder = match kind {
        Kind::At(address) => zbus::connection::Builder::address(address)?,
        Kind::Session => zbus::connection::Builder::session()?,
        Kind::System => zbus::connection::Builder::system()?,
    };
    let conn = builder.method_timeout(timeout).build().await?;
    // Drained on the connection's executor so a slow service never stalls
    // the replies to its own method calls.
    let mut stream = MessageStream::from(&conn);
    let tx = inbox.tx.clone();
    conn.executor()
        .spawn(
            async move {
                while let Some(message) = stream.next().await {
                    let Ok(message) = message else { break };
                    if message.header().message_type() == zbus::message::Type::Signal
                        && tx.try_send(Input::Signal(message)).is_err()
                    {
                        return;
                    }
                }
                let _ = tx.try_send(Input::Lost);
            },
            "signals",
        )
        .detach();
    for rule in rules {
        daemon(&conn, "AddMatch", &(*rule,)).await?;
    }
    Ok(conn)
}

/// [`connect`] until it works. While the bus is unreachable, `offline` reports
/// the empty state. `None` when the service is to stop.
pub(crate) async fn reach(
    kind: Kind<'_>,
    timeout: Duration,
    rules: &[&str],
    inbox: &Inbox,
    sink: &crate::Sink,
    what: &str,
    mut offline: impl FnMut(),
) -> Option<Connection> {
    loop {
        match connect(kind, timeout, rules, inbox).await {
            Ok(conn) => return Some(conn),
            Err(error) => {
                tracing::debug!(%error, what, "no bus");
                offline();
                if !unreachable(inbox, what, sink).await {
                    return None;
                }
            }
        }
    }
}

/// Wait for a command before the bus is tried again (no polling). False to stop.
pub(crate) async fn unreachable(inbox: &Inbox, what: &str, sink: &crate::Sink) -> bool {
    loop {
        match inbox.next().await {
            Input::Stop => return false,
            Input::Command(command) => {
                // Only what the user asked for; the shell sends these by itself.
                let unasked = matches!(
                    command,
                    ServiceCommand::ScanWifi(_)
                        | ServiceCommand::LockReady
                        | ServiceCommand::NotificationClosed { .. }
                );
                if !unasked {
                    sink.failed(format!("{what} is not available on this computer."));
                }
                return true;
            }
            Input::Signal(_) | Input::Lost => {}
        }
    }
}

pub(crate) async fn call<B>(
    conn: &Connection,
    dest: &str,
    path: &str,
    iface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<Message>
where
    B: zbus::export::serde::Serialize + DynamicType,
{
    conn.call_method(Some(dest), path, Some(iface), method, body)
        .await
}

/// A call to the bus daemon itself.
pub(crate) async fn daemon<B>(conn: &Connection, method: &str, body: &B) -> zbus::Result<Message>
where
    B: zbus::export::serde::Serialize + DynamicType,
{
    call(
        conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        method,
        body,
    )
    .await
}

pub(crate) async fn get_all(
    conn: &Connection,
    dest: &str,
    path: &str,
    iface: &str,
) -> zbus::Result<Props> {
    let reply = call(
        conn,
        dest,
        path,
        "org.freedesktop.DBus.Properties",
        "GetAll",
        &(iface,),
    )
    .await?;
    reply.body().deserialize()
}

pub(crate) async fn set_property(
    conn: &Connection,
    dest: &str,
    path: &str,
    iface: &str,
    name: &str,
    value: Value<'_>,
) -> zbus::Result<()> {
    call(
        conn,
        dest,
        path,
        "org.freedesktop.DBus.Properties",
        "Set",
        &(iface, name, value),
    )
    .await?;
    Ok(())
}

pub(crate) async fn has_owner(conn: &Connection, name: &str) -> bool {
    daemon(conn, "NameHasOwner", &(name,))
        .await
        .and_then(|reply| reply.body().deserialize::<bool>())
        .unwrap_or(false)
}

/// False only for a `PropertiesChanged` that names none of the properties in
/// `read`, which therefore cannot change what a service shows.
pub(crate) fn touches(message: &Message, read: &[&str]) -> bool {
    if message
        .header()
        .member()
        .is_none_or(|m| m.as_str() != "PropertiesChanged")
    {
        return true;
    }
    let body = message.body();
    body.deserialize::<(&str, HashMap<&str, Value>, Vec<&str>)>()
        .map_or(true, |(_, changed, invalidated)| {
            let mut names = changed.keys().chain(&invalidated);
            names.any(|name| read.contains(name))
        })
}

/// A basic property by type; strings borrow from `props`.
pub(crate) fn get<'a, T>(props: &'a Props, key: &str) -> Option<T>
where
    T: TryFrom<&'a Value<'a>>,
    T::Error: Into<zbus::zvariant::Error>,
{
    props.get(key)?.downcast_ref().ok()
}
/// A property that has to be copied out, such as an array or a dictionary.
pub(crate) fn owned<T: TryFrom<OwnedValue>>(props: &Props, key: &str) -> Option<T> {
    T::try_from(props.get(key)?.try_clone().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_property_changes_of_no_interest_are_skipped() {
        let changed = |names: &[&str], invalidated: &[&str]| {
            let values: HashMap<&str, Value> = names.iter().map(|n| (*n, 1u8.into())).collect();
            Message::signal("/a", "org.freedesktop.DBus.Properties", "PropertiesChanged")
                .and_then(|m| m.build(&("iface", values, invalidated.to_vec())))
                .expect("signal")
        };
        let read = ["Strength", "Alias"];
        assert!(!touches(&changed(&["RSSI"], &["LastSeen"]), &read));
        assert!(touches(&changed(&["RSSI", "Alias"], &[]), &read));
        assert!(touches(&changed(&[], &["Strength"]), &read));
        let other = Message::signal("/a", "a.b", "InterfacesAdded")
            .and_then(|m| m.build(&()))
            .expect("signal");
        assert!(touches(&other, &read));
    }
}
