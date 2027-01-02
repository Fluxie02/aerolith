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
    identity: Option<String>,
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
    bus::daemon(conn, "GetNameOwner", &(name,))
        .await
        .and_then(|r| r.body().deserialize::<String>())
        .ok()
}

/// The player's `Identity`, which stays the same while it runs.
async fn identity(conn: &Connection, name: &str) -> Option<String> {
    let root = bus::get_all(conn, name, PATH, "org.mpris.MediaPlayer2")
        .await
        .ok()?;
    bus::get::<&str>(&root, "Identity").map(|id| cap(id.to_string()))
}

async fn read(conn: &Connection, name: &str, identity: Option<&str>) -> Option<Media> {
    let p = bus::get_all(conn, name, PATH, PLAYER).await.ok()?;
    let metadata = bus::owned::<bus::Props>(&p, "Metadata").unwrap_or_default();
    let artist = bus::owned::<Vec<String>>(&metadata, "xesam:artist")
        .map(|a| a.join(", "))
        .unwrap_or_default();
    let title = bus::get::<&str>(&metadata, "xesam:title").unwrap_or_default();
    Some(Media {
        player: match identity {
            Some(identity) => identity.to_string(),
            None => cap(name.trim_start_matches(PREFIX).to_string()),
        },
        title: cap(title.to_string()),
        artist: cap(artist),
        playing: bus::get(&p, "PlaybackStatus") == Some("Playing"),
        can_next: bus::get(&p, "CanGoNext") == Some(true),
        can_previous: bus::get(&p, "CanGoPrevious") == Some(true),
    })
}

/// Read a player again; `identity` is what is known of it already.
async fn update(
    conn: &Connection,
    players: &mut BTreeMap<String, Player>,
    name: String,
    owner: String,
    mut identity: Option<String>,
    seq: &mut u64,
) {
    if identity.is_none() {
        identity = self::identity(conn, &name).await;
    }
    let Some(media) = read(conn, &name, identity.as_deref()).await else {
        players.remove(&name);
        return;
    };
    // New players and ones that start playing become the most recent.
    let seen = match players.get(&name) {
        Some(o) if o.media.playing || !media.playing => o.seen,
        _ => {
            *seq += 1;
            *seq
        }
    };
    let player = Player {
        owner,
        identity,
        media,
        seen,
    };
    players.insert(name, player);
}

async fn serve(address: Option<String>, inbox: Inbox, sink: Sink) {
    let mut state = Changed::new();
    let rules = [
        "type='signal',interface='org.freedesktop.DBus.Properties',path='/org/mpris/MediaPlayer2'",
        "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0namespace='org.mpris.MediaPlayer2'",
    ];
    let kind = address.as_deref().map_or(Kind::Session, Kind::At);
    let timeout = Duration::from_secs(3);
    let what = "Media control";
    let offline = || state.send(&sink, None, ServiceEvent::Media);
    let Some(conn) = bus::reach(kind, timeout, &rules, &inbox, &sink, what, offline).await else {
        return;
    };
    let mut players = BTreeMap::new();
    let mut seq = 0;
    let names = bus::daemon(&conn, "ListNames", &())
        .await
        .and_then(|r| r.body().deserialize::<Vec<String>>())
        .unwrap_or_default();
    for name in names.into_iter().filter(|n| n.starts_with(PREFIX)) {
        if let Some(owner) = owner_of(&conn, &name).await {
            update(&conn, &mut players, name, owner, None, &mut seq).await;
        }
    }
    loop {
        let media = pick(&players).map(|(_, p)| p.media.clone());
        state.send(&sink, media, ServiceEvent::Media);
        match inbox.next().await {
            Input::Signal(message) => {
                let header = message.header();
                if header
                    .member()
                    .is_some_and(|m| m.as_str() == "NameOwnerChanged")
                {
                    if let Ok((name, _, new)) =
                        message.body().deserialize::<(String, String, String)>()
                        && name.starts_with(PREFIX)
                    {
                        players.remove(&name);
                        if !new.is_empty() {
                            update(&conn, &mut players, name, new, None, &mut seq).await;
                        }
                    }
                    continue;
                }
                // A change of the player interface leaves the identity alone.
                let body = message.body();
                let of_player = body
                    .deserialize::<(&str, bus::Props, Vec<&str>)>()
                    .is_ok_and(|(interface, ..)| interface == PLAYER);
                // One program may have more than one player.
                let sender = header.sender().map_or("", |s| s.as_str());
                let changed: Vec<_> = players
                    .iter()
                    .filter(|(_, p)| p.owner == sender)
                    .map(|(name, p)| (name.clone(), p.identity.clone().filter(|_| of_player)))
                    .collect();
                for (name, identity) in changed {
                    let owner = sender.to_string();
                    update(&conn, &mut players, name, owner, identity, &mut seq).await;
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
