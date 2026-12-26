//! D-Bus plumbing shared by the bus services. Each service thread runs one
//! future that waits on a single channel fed by commands and signals.

use aerolith_types::ServiceCommand;
use futures_lite::StreamExt;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zbus::zvariant::{DynamicType, OwnedObjectPath, OwnedValue, Value};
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Kind {
    Session,
    System,
}

/// Connect to a bus (`address` overrides it) and forward the signals matching
/// `rules` into `inbox`.
pub(crate) async fn connect(
    kind: Kind,
    address: Option<&str>,
    timeout: Duration,
    rules: &[&str],
    inbox: &Inbox,
) -> zbus::Result<Connection> {
    let builder = match (address, kind) {
        (Some(address), _) => zbus::connection::Builder::address(address)?,
        (None, Kind::Session) => zbus::connection::Builder::session()?,
        (None, Kind::System) => zbus::connection::Builder::system()?,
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
        call(
            &conn,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "AddMatch",
            &(*rule,),
        )
        .await?;
    }
    Ok(conn)
}

/// Run a bus service: if the bus itself is unreachable, wait for a command
/// before trying again (no polling).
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
    call(
        conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        &(name,),
    )
    .await
    .and_then(|reply| reply.body().deserialize::<bool>())
    .unwrap_or(false)
}

pub(crate) fn member(message: &Message) -> String {
    message
        .header()
        .member()
        .map(|m| m.to_string())
        .unwrap_or_default()
}

pub(crate) fn b(props: &Props, key: &str) -> Option<bool> {
    props.get(key)?.downcast_ref::<bool>().ok()
}
pub(crate) fn u(props: &Props, key: &str) -> Option<u32> {
    props.get(key)?.downcast_ref::<u32>().ok()
}
pub(crate) fn y(props: &Props, key: &str) -> Option<u8> {
    props.get(key)?.downcast_ref::<u8>().ok()
}
pub(crate) fn x(props: &Props, key: &str) -> Option<i64> {
    props.get(key)?.downcast_ref::<i64>().ok()
}
pub(crate) fn d(props: &Props, key: &str) -> Option<f64> {
    props.get(key)?.downcast_ref::<f64>().ok()
}
pub(crate) fn s(props: &Props, key: &str) -> Option<String> {
    Some(props.get(key)?.downcast_ref::<&str>().ok()?.to_string())
}
pub(crate) fn path(props: &Props, key: &str) -> Option<String> {
    let value = props.get(key)?.try_clone().ok()?;
    Some(OwnedObjectPath::try_from(value).ok()?.as_str().to_string())
}
pub(crate) fn owned<T: TryFrom<OwnedValue>>(props: &Props, key: &str) -> Option<T> {
    T::try_from(props.get(key)?.try_clone().ok()?).ok()
}
