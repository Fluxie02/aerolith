//! MPRIS media players. Signals only; no position polling.

use crate::bus::{self, Inbox, Input, Kind};
use crate::{Changed, Sink};
use aerolith_types::{Media, ServiceCommand, ServiceEvent};
use std::collections::BTreeMap;
use std::time::Duration;
use zbus::Connection;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

pub(crate) fn run(address: Option<String>, inbox: Inbox, sink: Sink) {
    zbus::block_on(serve(address, inbox, sink));
}

struct Player {
    owner: String,
    media: Media,
    /// Higher is more recently active.
    seen: u64,
}

/// The playing player, else the most recently active one.
fn pick(players: &BTreeMap<String, Player>) -> Option<(&String, &Player)> {
    players
        .iter()
        .max_by_key(|(_, p)| (p.media.playing, p.seen))
}

fn cap(mut text: String) -> String {
    if let Some((at, _)) = text.char_indices().nth(200) {
        text.truncate(at);
    }
    text
}

async fn owner_of(conn: &Connection, name: &str) -> Option<String> {
    bus::call(
        conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "GetNameOwner",
        &(name,),
    )
    .await
    .and_then(|r| r.body().deserialize::<String>())
    .ok()
}

async fn read(conn: &Connection, name: &str) -> Option<Media> {
    let p = bus::get_all(conn, name, PATH, PLAYER).await.ok()?;
    let identity = bus::get_all(conn, name, PATH, "org.mpris.MediaPlayer2")
        .await
        .ok()
        .and_then(|r| bus::s(&r, "Identity"))
        .unwrap_or_else(|| name.trim_start_matches(PREFIX).to_string());
    let metadata = bus::owned::<bus::Props>(&p, "Metadata").unwrap_or_default();
    let artist = bus::owned::<Vec<String>>(&metadata, "xesam:artist")
        .map(|a| a.join(", "))
        .unwrap_or_default();
    Some(Media {
        player: cap(identity),
        title: cap(bus::s(&metadata, "xesam:title").unwrap_or_default()),
        artist: cap(artist),
        playing: bus::s(&p, "PlaybackStatus").as_deref() == Some("Playing"),
        can_next: bus::b(&p, "CanGoNext") == Some(true),
        can_previous: bus::b(&p, "CanGoPrevious") == Some(true),
    })
}

async fn update(
    conn: &Connection,
    players: &mut BTreeMap<String, Player>,
    name: &str,
    seq: &mut u64,
) {
    let Some(owner) = owner_of(conn, name).await else {
        players.remove(name);
        return;
    };
    let Some(media) = read(conn, name).await else {
        players.remove(name);
        return;
    };
    let old = players.get(name);
    // New players and ones that start playing become the most recent.
    let seen = match old {
        Some(o) if o.media.playing || !media.playing => o.seen,
        _ => {
            *seq += 1;
            *seq
        }
    };
    players.insert(name.to_string(), Player { owner, media, seen });
}

async fn serve(address: Option<String>, inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let rules = [
        "type='signal',interface='org.freedesktop.DBus.Properties',path='/org/mpris/MediaPlayer2'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'",
    ];
    let conn = loop {
        let timeout = Duration::from_secs(3);
        match bus::connect(Kind::Session, address.as_deref(), timeout, &rules, &inbox).await {
            Ok(conn) => break conn,
            Err(error) => {
                tracing::debug!(%error, "no session bus for media players");
                state.send(&sink, None, ServiceEvent::Media);
                if !bus::unreachable(&inbox, "Media control", &sink).await {
                    return;
                }
            }
        }
    };
    let mut players = BTreeMap::new();
    let mut seq = 0;
    let names = bus::call(
        &conn,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "ListNames",
        &(),
    )
    .await
    .and_then(|r| r.body().deserialize::<Vec<String>>())
    .unwrap_or_default();
    for name in names.iter().filter(|n| n.starts_with(PREFIX)) {
        update(&conn, &mut players, name, &mut seq).await;
    }
    loop {
        let media = pick(&players).map(|(_, p)| p.media.clone());
        state.send(&sink, media, ServiceEvent::Media);
        match inbox.next().await {
            Input::Signal(message) => {
                if bus::member(&message) == "NameOwnerChanged" {
                    if let Ok((name, _, new)) =
                        message.body().deserialize::<(String, String, String)>()
                        && name.starts_with(PREFIX)
                    {
                        players.remove(&name);
                        if !new.is_empty() {
                            update(&conn, &mut players, &name, &mut seq).await;
                        }
                    }
                } else {
                    let sender = message.header().sender().map(|s| s.to_string());
                    let name = players
                        .iter()
                        .find(|(_, p)| Some(&p.owner) == sender.as_ref())
                        .map(|(n, _)| n.clone());
                    if let Some(name) = name {
                        update(&conn, &mut players, &name, &mut seq).await;
                    }
                }
            }
            Input::Command(command) => {
                let method = match command {
                    ServiceCommand::MediaPlayPause => "PlayPause",
                    ServiceCommand::MediaNext => "Next",
                    ServiceCommand::MediaPrevious => "Previous",
                    _ => continue,
                };
                let Some((name, player)) = pick(&players) else {
                    sink.failed("Nothing is playing.");
                    continue;
                };
                if let Err(error) = bus::call(&conn, name, PATH, PLAYER, method, &()).await {
                    tracing::warn!(%error, "media {method} failed");
                    sink.failed(format!("{} did not respond.", player.media.player));
                }
            }
            Input::Lost => break,
            Input::Stop => return,
        }
    }
    state.send(&sink, None, ServiceEvent::Media);
}
