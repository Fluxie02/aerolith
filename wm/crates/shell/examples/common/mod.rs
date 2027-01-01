//! A made-up but realistic desktop for the examples.

use aerolith_config::Config;
use aerolith_shell::{LocalTime, LockModel, Model};
use aerolith_types::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn icons(dir: &Path) -> Vec<PathBuf> {
    let colors = [
        "#e8833a", "#4a90d9", "#3b3b3b", "#2d8f5c", "#b84a9c", "#d9b23a", "#5661c9", "#c94a4a",
    ];
    let _ = std::fs::create_dir_all(dir);
    colors
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let path = dir.join(format!("icon{i}.svg"));
            let inner = match i % 4 {
                0 => "<circle cx='24' cy='24' r='11' fill='#fff'/>",
                1 => "<rect x='13' y='13' width='22' height='22' fill='#fff'/>",
                2 => "<path d='M12 16l8 8-8 8M24 33h12' stroke='#8f8' stroke-width='4' fill='none'/>",
                _ => "<path d='M24 10l14 26H10z' fill='#fff'/>",
            };
            let svg = format!(
                "<svg xmlns='http://www.w3.org/2000/svg' width='48' height='48'><rect width='48' height='48' rx='10' fill='{c}'/>{inner}</svg>"
            );
            // Renamed into place: tests run at the same time and share these
            // files, and none may read one that is half written.
            let part = dir.join(format!(
                "icon{i}.{}.{:?}.part",
                std::process::id(),
                std::thread::current().id()
            ));
            let _ = std::fs::write(&part, svg).and_then(|()| std::fs::rename(&part, &path));
            path
        })
        .collect()
}

pub fn model(dir: &Path, scheme: &str, output: (i32, i32), scale: f64) -> Model {
    let icon = icons(&dir.join("icons"));
    let app = |i: usize, id: &str, name: &str, desc: &str| App {
        id: id.into(),
        name: name.into(),
        description: desc.into(),
        icon: Some(icon[i].clone()),
        ..App::default()
    };
    let apps = vec![
        app(0, "org.mozilla.firefox", "Firefox", "Web browser"),
        app(2, "foot", "Foot", "Terminal"),
        app(1, "code", "Code", "Text editor"),
        app(3, "org.gnome.Nautilus", "Files", "File manager"),
        app(4, "mpv", "mpv Media Player", "Video player"),
        app(
            5,
            "org.keepassxc.KeePassXC",
            "KeePassXC",
            "Password manager",
        ),
        app(6, "discord", "Discord", "Chat"),
        app(7, "steam", "Steam", "Games"),
    ];
    let (ow, oh) = output;
    let bar = 32;
    let win =
        |id: u64, app: &str, title: &str, ws: Option<u32>, r: (f64, f64, f64, f64)| WindowInfo {
            id,
            title: title.into(),
            app_id: app.into(),
            workspace: ws,
            rect: Rect::new(
                (r.0 * ow as f64) as i32,
                bar + (r.1 * (oh - bar) as f64) as i32,
                (r.2 * ow as f64) as i32,
                (r.3 * (oh - bar) as f64) as i32,
            ),
            focused: id == 1,
            floating: false,
            fullscreen: false,
            pid: None,
        };
    let windows = vec![
        win(
            1,
            "foot",
            "pilot@aerolith: ~/projects/aerolith",
            Some(1),
            (0.01, 0.01, 0.48, 0.98),
        ),
        win(
            2,
            "org.mozilla.firefox",
            "Wayland protocol documentation — Mozilla Firefox",
            Some(2),
            (0.01, 0.01, 0.6, 0.98),
        ),
        win(
            3,
            "org.gnome.Nautilus",
            "Downloads",
            Some(2),
            (0.62, 0.01, 0.37, 0.48),
        ),
        win(
            4,
            "code",
            "lib.rs — aerolith",
            Some(3),
            (0.01, 0.01, 0.98, 0.98),
        ),
        win(5, "discord", "#general", Some(2), (0.62, 0.5, 0.37, 0.49)),
        win(6, "foot", "Build output", None, (0.2, 0.2, 0.6, 0.6)),
        win(
            7,
            "mpv",
            "Holiday video 2026.mkv",
            None,
            (0.2, 0.2, 0.6, 0.6),
        ),
    ];
    let workspaces = (1..=5)
        .map(|i| WorkspaceInfo {
            id: i,
            name: i.to_string(),
            output: "DP-1".into(),
            windows: windows.iter().filter(|w| w.workspace == Some(i)).count(),
            visible: i == 1,
            focused: i == 1,
            urgent: i == 3,
        })
        .collect();
    let (mut config, _) = Config::parse("");
    config.theme.scheme = scheme.into();
    let note = |id, app: &str, summary: &str, body: &str, urgency, actions: &[(&str, &str)]| {
        Notification {
            id,
            app: app.into(),
            summary: summary.into(),
            body: body.into(),
            urgency,
            actions: actions
                .iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            has_default_action: true,
            timeout_ms: Some(5000),
            transient: false,
        }
    };
    let notices = vec![
        note(
            1,
            "Discord",
            "Maya",
            "Are we still on for tonight? I can bring the second controller if you want to try the co-op mode.",
            Urgency::Normal,
            &[("reply", "Reply"), ("read", "Mark as read")],
        ),
        note(
            2,
            "Battery",
            "Battery low",
            "12% remaining",
            Urgency::Critical,
            &[],
        ),
        note(3, "Files", "Copy finished", "", Urgency::Low, &[]),
    ];
    Model {
        config: Arc::new(config),
        config_errors: Arc::default(),
        time: LocalTime {
            year: 2026,
            month: 10,
            day: 27,
            weekday: 1,
            hour: 21,
            minute: 24,
            second: 8,
        },
        outputs: Arc::new(vec![OutputInfo {
            name: "DP-1".into(),
            description: "Demo".into(),
            rect: Rect::new(0, 0, ow, oh),
            scale,
            mode: String::new(),
            modes: Vec::new(),
            vrr: false,
            focused: true,
            fullscreen: false,
        }]),
        workspaces: Arc::new(workspaces),
        windows: Arc::new(windows),
        hatch_open: false,
        audio: Some(Audio {
            volume: 42,
            muted: false,
            mic_muted: Some(false),
            mic_in_use: true,
            outputs: vec![
                AudioDevice {
                    id: 1,
                    name: "Studio speakers".into(),
                    active: true,
                },
                AudioDevice {
                    id: 2,
                    name: "Wireless headphones".into(),
                    active: false,
                },
            ],
        }),
        battery: Some(Battery {
            percent: 81,
            charging: false,
            minutes_left: Some(190),
        }),
        network: Some(Network {
            wired: false,
            wifi_enabled: Some(true),
            ssid: Some("Home network".into()),
            signal: Some(78),
            networks: ["Home network", "Cafe guest", "Neighbour 5G"]
                .iter()
                .enumerate()
                .map(|(i, s)| WifiNetwork {
                    ssid: s.to_string(),
                    signal: 78 - 20 * i as u32,
                    secured: i != 1,
                    known: i == 0,
                    active: i == 0,
                })
                .collect(),
        }),
        bluetooth: Some(Bluetooth {
            enabled: true,
            devices: vec![BluetoothDevice {
                address: "00:11".into(),
                name: "Game controller".into(),
                connected: true,
                battery: Some(60),
            }],
        }),
        media: Some(Media {
            player: "mpv".into(),
            title: "Weightless".into(),
            artist: "Marconi Union".into(),
            playing: true,
            can_next: true,
            can_previous: true,
        }),
        brightness: Some(70),
        telemetry: Some(Arc::new(Telemetry {
            cores: (0..16).map(|i| ((i * 37) % 90) as f32 + 4.0).collect(),
            cpu: 23.0,
            mem_used_kib: 9 << 20,
            mem_total_kib: 32 << 20,
            swap_used_kib: 1 << 19,
            swap_total_kib: 8 << 20,
            cpu_temp_c: Some(54.0),
            gpu_percent: None,
            gpu_temp_c: Some(48.0),
            net_down: 2_400_000,
            net_up: 90_000,
            processes: [
                "firefox",
                "foot",
                "code",
                "discord",
                "mpv",
                "Xwayland",
                "pipewire",
                "aerolith-wm",
                "steam",
                "rust-analyzer",
            ]
            .iter()
            .enumerate()
            .map(|(i, n)| Process {
                pid: 100 + i as i32,
                name: n.to_string(),
                cpu: 14.0 / (i as f32 + 1.0),
                mem_kib: (1_800_000 / (i as u64 + 1)) + 40_000,
            })
            .collect(),
        })),
        apps: Arc::new(apps),
        notices: notices.clone(),
        history: Arc::new(notices),
        do_not_disturb: false,
        screen_shared: false,
        osd: Some(aerolith_shell::Osd::Volume {
            percent: 42,
            muted: false,
        }),
        lock: LockModel {
            typed: 7,
            checking: false,
            message: Some("Wrong password".into()),
            caps_lock: true,
            user: "pilot".into(),
        },
    }
}

/// A picture put together from its tiles, as the compositor does.
#[derive(Default, Clone)]
#[allow(dead_code)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[allow(dead_code)]
impl Picture {
    pub fn apply(&mut self, painted: &aerolith_shell::Painted) {
        if painted.whole {
            (self.width, self.height) = (painted.width, painted.height);
            // Not zero, so that a part no tile covers is noticed.
            self.pixels = vec![0xa5; (self.width * self.height * 4) as usize];
        }
        assert_eq!((self.width, self.height), (painted.width, painted.height));
        for tile in &painted.tiles {
            let r = tile.rect;
            assert!(r.x >= 0 && r.y >= 0 && r.w > 0 && r.h > 0);
            assert!(r.right() as u32 <= self.width && r.bottom() as u32 <= self.height);
            assert_eq!(tile.rows().count(), r.h as usize);
            for (i, from) in tile.rows().enumerate() {
                let at = ((r.y as usize + i) * self.width as usize + r.x as usize) * 4;
                self.pixels[at..at + from.len()].copy_from_slice(from);
            }
        }
    }
}
