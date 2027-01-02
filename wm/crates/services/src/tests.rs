//! Test helpers and end-to-end tests on a private bus.

use crate::{Sink, bus, mpris, notify};
use aerolith_types::{ServiceCommand, ServiceEvent, Urgency};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use zbus::blocking::{Connection, MessageIterator, connection::Builder};
use zbus::zvariant::Value;

pub(crate) struct TempDir(PathBuf);

impl TempDir {
    pub(crate) fn new(tag: &str) -> TempDir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("aerolith-{tag}-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).expect("temp dir");
        TempDir(path)
    }
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("mkdir");
    }
    std::fs::write(path, text).expect("write");
}

struct PrivateBus {
    daemon: Child,
    address: String,
}

impl PrivateBus {
    fn start() -> Option<PrivateBus> {
        let spawned = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address"])
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut daemon) = spawned else {
            eprintln!("skipped: dbus-daemon is not installed");
            return None;
        };
        let mut address = String::new();
        BufReader::new(daemon.stdout.take()?)
            .read_line(&mut address)
            .ok()?;
        Some(PrivateBus {
            daemon,
            address: address.trim().to_string(),
        })
    }
    fn client(&self) -> Connection {
        Builder::address(self.address.as_str())
            .expect("address")
            .build()
            .expect("connect")
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn events() -> (Sink, Receiver<ServiceEvent>) {
    let (tx, rx) = channel();
    let sink = Sink::new(move |e| {
        let _ = tx.send(e);
    });
    (sink, rx)
}

fn next(rx: &Receiver<ServiceEvent>) -> ServiceEvent {
    rx.recv_timeout(Duration::from_secs(10)).expect("an event")
}

fn wait_for_owner(client: &Connection, name: &str) {
    let dbus = zbus::blocking::fdo::DBusProxy::new(client).expect("proxy");
    let name = zbus::names::BusName::try_from(name).expect("name");
    for _ in 0..500 {
        if dbus.name_has_owner(name.clone()).expect("call") {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("{name} never appeared");
}

fn send_notify(client: &Connection, replaces: u32, body: &str, timeout: i32) -> u32 {
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("urgency", Value::U8(2));
    hints.insert("transient", Value::Bool(true));
    let actions = vec!["default", "Open", "reply", "Reply"];
    let args = ("app", replaces, "", "Sum", body, actions, hints, timeout);
    client
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "Notify",
            &args,
        )
        .expect("Notify")
        .body()
        .deserialize()
        .expect("id")
}

#[test]
fn notification_server_end_to_end() {
    let Some(private) = PrivateBus::start() else {
        return;
    };
    let (sink, rx) = events();
    let (mailbox, inbox) = bus::mailbox();
    let address = private.address.clone();
    let server = std::thread::spawn(move || notify::run(Some(address), inbox, sink));
    let client = private.client();
    wait_for_owner(&client, "org.freedesktop.Notifications");
    let rule = "type='signal',interface='org.freedesktop.Notifications'";
    let signals = MessageIterator::for_match_rule(
        zbus::MatchRule::try_from(rule).expect("rule"),
        &client,
        None,
    )
    .expect("subscribe");
    let mut signals = signals.map(|m| m.expect("signal"));

    let id = send_notify(&client, 0, "<b>bold</b> &amp; more", -1);
    let ServiceEvent::Notify(n) = next(&rx) else {
        panic!("expected a notification")
    };
    assert_eq!((n.id, n.body.as_str()), (id, "bold & more"));
    assert_eq!(n.urgency, Urgency::Critical);
    assert_eq!(n.timeout_ms, None, "critical defaults to never");
    assert!(n.transient && n.has_default_action);
    assert_eq!(n.actions, [("reply".to_string(), "Reply".to_string())]);

    assert_eq!(send_notify(&client, id, "again", 1234), id);
    let ServiceEvent::Notify(n) = next(&rx) else {
        panic!("expected the replacement")
    };
    assert_eq!((n.id, n.timeout_ms), (id, Some(1234)));

    mailbox.send(ServiceCommand::NotificationAction {
        id,
        key: "reply".into(),
    });
    let signal = signals.next().expect("ActionInvoked");
    assert_eq!(
        signal.body().deserialize::<(u32, String)>().expect("body"),
        (id, "reply".to_string())
    );
    mailbox.send(ServiceCommand::NotificationClosed { id, expired: true });
    let signal = signals.next().expect("NotificationClosed");
    assert_eq!(
        signal.body().deserialize::<(u32, u32)>().expect("body"),
        (id, 1)
    );

    let other = send_notify(&client, 0, "x", 0);
    assert_ne!(other, id);
    next(&rx);
    client
        .call_method(
            Some("org.freedesktop.Notifications"),
            "/org/freedesktop/Notifications",
            Some("org.freedesktop.Notifications"),
            "CloseNotification",
            &(other,),
        )
        .expect("CloseNotification");
    assert_eq!(next(&rx), ServiceEvent::NotificationClosed(other));
    let signal = signals.next().expect("NotificationClosed");
    assert_eq!(
        signal.body().deserialize::<(u32, u32)>().expect("body"),
        (other, 3)
    );

    mailbox.stop();
    server.join().expect("server thread");
}

struct Player {
    status: String,
    calls: std::sync::mpsc::Sender<&'static str>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
impl Player {
    fn play_pause(&self) {
        let _ = self.calls.send("PlayPause");
    }
    #[zbus(property)]
    fn playback_status(&self) -> String {
        self.status.clone()
    }
    #[zbus(property)]
    fn can_go_next(&self) -> bool {
        true
    }
    #[zbus(property)]
    fn can_go_previous(&self) -> bool {
        false
    }
    #[zbus(property)]
    fn metadata(&self) -> HashMap<String, Value<'_>> {
        HashMap::from([
            ("xesam:title".to_string(), Value::from("Song")),
            ("xesam:artist".to_string(), Value::from(vec!["A", "B"])),
        ])
    }
}

struct Root {
    reads: std::sync::Arc<AtomicU32>,
}

#[zbus::interface(name = "org.mpris.MediaPlayer2")]
impl Root {
    #[zbus(property)]
    fn identity(&self) -> &'static str {
        self.reads.fetch_add(1, Ordering::SeqCst);
        "Test Player"
    }
}

#[test]
fn media_player_end_to_end() {
    let Some(private) = PrivateBus::start() else {
        return;
    };
    let (sink, rx) = events();
    let (mailbox, inbox) = bus::mailbox();
    let address = private.address.clone();
    let service = std::thread::spawn(move || mpris::run(Some(address), inbox, sink));
    assert_eq!(next(&rx), ServiceEvent::Media(None));

    let (calls, called) = channel();
    let path = "/org/mpris/MediaPlayer2";
    let player = private.client();
    player
        .object_server()
        .at(
            path,
            Player {
                status: "Paused".into(),
                calls,
            },
        )
        .expect("serve");
    player
        .request_name("org.mpris.MediaPlayer2.test")
        .expect("name");
    let ServiceEvent::Media(Some(media)) = next(&rx) else {
        panic!("expected the player")
    };
    assert_eq!(
        (media.title.as_str(), media.artist.as_str()),
        ("Song", "A, B")
    );
    assert_eq!(media.player, "test");
    assert!(!media.playing && media.can_next && !media.can_previous);

    let iface = player
        .object_server()
        .interface::<_, Player>(path)
        .expect("iface");
    iface.get_mut().status = "Playing".into();
    zbus::block_on(iface.get().playback_status_changed(iface.signal_emitter())).expect("signal");
    let ServiceEvent::Media(Some(media)) = next(&rx) else {
        panic!("expected the change")
    };
    assert!(media.playing);

    // A change of the identity is read; changes of the player then reuse it.
    let reads = std::sync::Arc::new(AtomicU32::new(0));
    let root = Root {
        reads: reads.clone(),
    };
    player.object_server().at(path, root).expect("serve");
    let root = player
        .object_server()
        .interface::<_, Root>(path)
        .expect("root");
    zbus::block_on(root.get().identity_changed(root.signal_emitter())).expect("signal");
    let ServiceEvent::Media(Some(media)) = next(&rx) else {
        panic!("expected the identity")
    };
    assert_eq!(media.player, "Test Player");
    let before = reads.load(Ordering::SeqCst);
    iface.get_mut().status = "Paused".into();
    zbus::block_on(iface.get().playback_status_changed(iface.signal_emitter())).expect("signal");
    let ServiceEvent::Media(Some(media)) = next(&rx) else {
        panic!("expected the pause")
    };
    assert_eq!(
        (media.player.as_str(), media.playing),
        ("Test Player", false)
    );
    assert_eq!(reads.load(Ordering::SeqCst), before);

    mailbox.send(ServiceCommand::MediaPlayPause);
    assert_eq!(
        called.recv_timeout(Duration::from_secs(10)),
        Ok("PlayPause")
    );

    drop((iface, root));
    drop(player);
    assert_eq!(next(&rx), ServiceEvent::Media(None));
    mailbox.stop();
    service.join().expect("service thread");
}

#[test]
fn brightness_follows_the_fake_sysfs() {
    let tmp = TempDir::new("sysfs");
    let device = tmp.path().join("class/backlight/panel");
    write(&device.join("max_brightness"), "200");
    write(&device.join("brightness"), "100");
    let (sink, rx) = events();
    let (mailbox, inbox) = crate::sys::mailbox();
    let root = tmp.path().to_path_buf();
    let service = std::thread::spawn(move || crate::brightness::run(root, true, inbox, sink));
    assert_eq!(next(&rx), ServiceEvent::Brightness(Some(50)));
    // A change made by somebody else.
    write(&device.join("brightness"), "20");
    let mut seen = next(&rx);
    // The truncation before the write may be observed on its own.
    while seen != ServiceEvent::Brightness(Some(10)) {
        seen = next(&rx);
    }
    mailbox.send(ServiceCommand::AdjustBrightness(5));
    while next(&rx) != ServiceEvent::Brightness(Some(15)) {}
    mailbox.stop();
    service.join().expect("service thread");
}
