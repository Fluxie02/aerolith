//! The `org.freedesktop.Notifications` server (spec 1.2).

use crate::Sink;
use crate::bus::{self, Inbox, Input, Kind};
use aerolith_types::{Notification, ServiceCommand, ServiceEvent, Urgency};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use zbus::Connection;
use zbus::zvariant::OwnedValue;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const DEFAULT_TIMEOUT_MS: u32 = 5000;
/// Open notifications remembered for CloseNotification.
const MAX_OPEN: usize = 500;
const REASON_EXPIRED: u32 = 1;
const REASON_DISMISSED: u32 = 2;
const REASON_CLOSED: u32 = 3;

#[derive(Default)]
struct Ids {
    last: u32,
    open: VecDeque<u32>,
}

impl Ids {
    fn open(&mut self, replaces: u32) -> u32 {
        let id = if replaces != 0 {
            replaces
        } else {
            loop {
                self.last = self.last.wrapping_add(1);
                if self.last != 0 && !self.open.contains(&self.last) {
                    break self.last;
                }
            }
        };
        if !self.open.contains(&id) {
            if self.open.len() >= MAX_OPEN {
                self.open.pop_front();
            }
            self.open.push_back(id);
        }
        id
    }
    fn close(&mut self, id: u32) -> bool {
        let at = self.open.iter().position(|&i| i == id);
        at.and_then(|at| self.open.remove(at)).is_some()
    }
}

fn lock(ids: &Mutex<Ids>) -> MutexGuard<'_, Ids> {
    ids.lock().unwrap_or_else(|e| e.into_inner())
}

/// Truncate to `max` characters.
fn cap(mut text: String, max: usize) -> String {
    if let Some((at, _)) = text.char_indices().nth(max) {
        text.truncate(at);
    }
    text
}

/// Remove markup tags (keeping an image's alt text) and decode entities.
pub(crate) fn strip_markup(input: &str) -> String {
    // Bound the work on hostile input.
    let end = input.char_indices().nth(16_000);
    let mut rest = &input[..end.map_or(input.len(), |(at, _)| at)];
    let mut plain = String::with_capacity(rest.len());
    while let Some(at) = rest.find('<') {
        plain.push_str(&rest[..at]);
        rest = &rest[at..];
        let tag_like = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/');
        match rest.find('>') {
            Some(end) if tag_like => {
                let tag = &rest[1..end];
                if tag.starts_with("img")
                    && let Some(alt) = tag.split("alt=\"").nth(1).and_then(|a| a.split('"').next())
                {
                    plain.push_str(alt);
                }
                if tag == "br" || tag == "br/" || tag == "br /" {
                    plain.push('\n');
                }
                rest = &rest[end + 1..];
            }
            _ => {
                plain.push('<');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    decode_entities(&plain)
}

fn decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let c = match &rest[1..end] {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                "nbsp" => ' ',
                e => {
                    let code = e.strip_prefix('#')?;
                    let n = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(n).filter(|&c| c != '\0')?
                }
            };
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

struct Server {
    sink: Sink,
    ids: Arc<Mutex<Ids>>,
}

fn hint_u32(hints: &HashMap<String, OwnedValue>, key: &str) -> Option<u32> {
    let v = hints.get(key)?;
    v.downcast_ref::<u8>()
        .map(u32::from)
        .or_else(|_| v.downcast_ref::<u32>())
        .or_else(|_| v.downcast_ref::<i32>().map(|i| i.max(0) as u32))
        .or_else(|_| v.downcast_ref::<bool>().map(u32::from))
        .ok()
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    #[allow(clippy::too_many_arguments)] // The signature is fixed by the spec.
    fn notify(
        &mut self,
        app_name: String,
        replaces_id: u32,
        _app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        let id = lock(&self.ids).open(replaces_id);
        let urgency = match hint_u32(&hints, "urgency") {
            Some(0) => Urgency::Low,
            Some(2) => Urgency::Critical,
            _ => Urgency::Normal,
        };
        let timeout_ms = match expire_timeout {
            0 => None,
            n if n > 0 => Some(n as u32),
            _ => (urgency != Urgency::Critical).then_some(DEFAULT_TIMEOUT_MS),
        };
        let mut has_default_action = false;
        let mut pairs = Vec::new();
        for pair in actions.as_chunks::<2>().0.iter().take(16) {
            if pair[0] == "default" {
                has_default_action = true;
            } else if pair[0].len() <= 1000 {
                // The key goes back as it came; a shortened one means nothing.
                pairs.push((pair[0].clone(), cap(pair[1].clone(), 80)));
            }
        }
        self.sink.emit(ServiceEvent::Notify(Notification {
            id,
            app: cap(app_name, 100),
            summary: cap(summary.replace('\n', " "), 200),
            body: cap(strip_markup(&body), 1000),
            urgency,
            actions: pairs,
            has_default_action,
            timeout_ms,
            transient: hint_u32(&hints, "transient").is_some_and(|v| v != 0),
        }));
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(connection)] conn: &Connection,
    ) -> zbus::fdo::Result<()> {
        if !lock(&self.ids).close(id) {
            return Err(zbus::fdo::Error::Failed("no such notification".into()));
        }
        self.sink.emit(ServiceEvent::NotificationClosed(id));
        closed(conn, id, REASON_CLOSED).await;
        Ok(())
    }

    fn get_capabilities(&self) -> Vec<&'static str> {
        vec!["actions", "body", "persistence"]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        ("AEROLITH", "AEROLITH", env!("CARGO_PKG_VERSION"), "1.2")
    }
}

async fn closed(conn: &Connection, id: u32, reason: u32) {
    if let Err(error) = conn
        .emit_signal(
            None::<&str>,
            PATH,
            NAME,
            "NotificationClosed",
            &(id, reason),
        )
        .await
    {
        tracing::debug!(%error, "cannot emit NotificationClosed");
    }
}

pub(crate) fn run(address: Option<String>, inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(address, inbox, sink));
}

async fn serve(address: Option<String>, inbox: Inbox, sink: Sink) {
    let ids = Arc::new(Mutex::new(Ids::default()));
    let conn = loop {
        let timeout = Duration::from_secs(5);
        let attempt = async {
            let kind = address.as_deref().map_or(Kind::Session, Kind::At);
            let conn = bus::connect(kind, timeout, &[], &inbox).await?;
            let server = Server {
                sink: sink.clone(),
                ids: ids.clone(),
            };
            conn.object_server().at(PATH, server).await?;
            // No flags: if another daemon owns the name we are queued and
            // take over when it leaves.
            let reply = conn
                .request_name_with_flags(NAME, Default::default())
                .await?;
            tracing::info!(?reply, "notification name requested");
            zbus::Result::Ok(conn)
        };
        match attempt.await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::warn!(%error, "cannot serve notifications");
                if !bus::unreachable(&inbox, "Notifications", &sink).await {
                    return;
                }
            }
        }
    };
    loop {
        match inbox.next().await {
            Input::Command(ServiceCommand::NotificationAction { id, key }) => {
                if let Err(error) = conn
                    .emit_signal(
                        None::<&str>,
                        PATH,
                        NAME,
                        "ActionInvoked",
                        &(id, key.as_str()),
                    )
                    .await
                {
                    tracing::debug!(%error, "cannot emit ActionInvoked");
                }
            }
            Input::Command(ServiceCommand::NotificationClosed { id, expired }) => {
                // Bound first: the guard must not live across the await.
                let was_open = lock(&ids).close(id);
                if was_open {
                    let reason = if expired {
                        REASON_EXPIRED
                    } else {
                        REASON_DISMISSED
                    };
                    closed(&conn, id, reason).await;
                }
            }
            Input::Command(_) | Input::Signal(_) => {}
            Input::Lost | Input::Stop => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tags_and_decodes_entities() {
        assert_eq!(
            strip_markup("<b>Hi</b> <a href=\"x\">there</a><img src=\"a\" alt=\"pic\"/>"),
            "Hi therepic"
        );
        assert_eq!(
            strip_markup("1 < 2 &amp;&amp; 3 > 2 &lt;b&gt; &#65;&#x42;"),
            "1 < 2 && 3 > 2 <b> AB"
        );
        assert_eq!(
            strip_markup("a &bogus; & <unclosed"),
            "a &bogus; & <unclosed"
        );
    }

    #[test]
    fn caps_on_character_boundaries() {
        assert_eq!(cap("éééé".into(), 2), "éé");
    }

    #[test]
    fn replacing_keeps_the_id() {
        let mut ids = Ids::default();
        let a = ids.open(0);
        assert_eq!(ids.open(a), a);
        assert!(ids.close(a));
        assert!(!ids.close(a));
        assert_ne!(ids.open(0), a);
    }
}
