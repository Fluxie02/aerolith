//! Panels are lists of rows. Each list is a plain function of the model, so
//! keyboard, mouse and painter see exactly the same thing.

use crate::Model;
use crate::actions::{TOPICS, topic};
use crate::launcher::{Found, Kind, app_for};
use crate::theme::{Rgba, SCHEMES, Sizes};
use aerolith_config::{Density, Motion, describe_action};
use aerolith_types::{Action, Urgency};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Act {
    #[default]
    None,
    /// Run and keep the panel open.
    Do(Vec<Action>),
    /// Close the panel, then run.
    Close(Vec<Action>),
    /// Needs a second Enter or click.
    Confirm(Action),
    /// Put this text into the launcher input.
    Fill(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    pub label: String,
    /// The current value of a setting.
    pub selected: bool,
    pub act: Act,
    /// Background, text and signal of a colour scheme.
    pub swatch: Option<[Rgba; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SliderKind {
    #[default]
    Volume,
    Brightness,
}

impl SliderKind {
    /// The action that moves the slider by this many percent.
    pub fn by(self, percent: i32) -> Action {
        match self {
            SliderKind::Volume => Action::Volume(percent),
            SliderKind::Brightness => Action::Brightness(percent),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum RowKind {
    Header,
    #[default]
    Item,
    Slider {
        value: Option<u32>,
        kind: SliderKind,
    },
    Cells(Vec<Cell>),
    /// Text only; `critical` marks a problem.
    Note,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Row {
    pub kind: RowKind,
    pub title: String,
    pub sub: String,
    pub right: String,
    pub icon: Option<PathBuf>,
    /// Room for an icon even without one.
    pub iconic: bool,
    /// The current device, network or window.
    pub active: bool,
    pub critical: bool,
    pub act: Act,
    /// Run by the Delete key.
    pub delete: Act,
}

impl Row {
    fn header(title: impl Into<String>) -> Row {
        Row {
            kind: RowKind::Header,
            title: title.into(),
            ..Row::default()
        }
    }
    fn note(title: impl Into<String>, critical: bool) -> Row {
        Row {
            kind: RowKind::Note,
            title: title.into(),
            critical,
            ..Row::default()
        }
    }
    fn cells(title: impl Into<String>, cells: Vec<Cell>) -> Row {
        Row {
            kind: RowKind::Cells(cells),
            title: title.into(),
            ..Row::default()
        }
    }
    pub fn selectable(&self) -> bool {
        !matches!(self.kind, RowKind::Header | RowKind::Note)
    }
    /// Cells per line.
    pub fn columns(&self) -> usize {
        match &self.kind {
            RowKind::Cells(c) if c.iter().any(|c| c.swatch.is_some()) => 4,
            RowKind::Cells(c) => c.len().clamp(1, 6),
            _ => 1,
        }
    }
    /// Logical height; depends on the row alone.
    pub fn height(&self, s: &Sizes, launcher: bool) -> f32 {
        let row = s.row as f32;
        match &self.kind {
            RowKind::Header => (row * 1.15).round(),
            RowKind::Item if launcher => (row * 1.65).round(),
            RowKind::Item if !self.sub.is_empty() => (row * 1.55).round(),
            RowKind::Item => (row * 1.2).round(),
            RowKind::Slider { .. } => (row * 1.8).round(),
            RowKind::Cells(c) => {
                let lines = c.len().div_ceil(self.columns()).max(1);
                let title = if self.title.is_empty() {
                    0.0
                } else {
                    (row * 0.7).round()
                };
                title + lines as f32 * (row + 6.0) + 6.0
            }
            RowKind::Note => row,
        }
    }
}

fn cell(label: impl Into<String>, act: Act) -> Cell {
    Cell {
        label: label.into(),
        act,
        ..Cell::default()
    }
}

fn run(a: Action) -> Act {
    Act::Do(vec![a])
}

pub fn launcher_rows(found: Vec<Found>) -> Vec<Row> {
    found
        .into_iter()
        .map(|f| Row {
            act: match (f.action, f.kind) {
                (Some(a), _) => Act::Close(vec![a]),
                (None, Kind::Calc) => Act::Fill(f.title.clone()),
                _ => Act::None,
            },
            title: f.title,
            sub: f.sub,
            right: f.kind.label().into(),
            icon: f.icon,
            iconic: true,
            ..Row::default()
        })
        .collect()
}

fn on_off(v: bool) -> &'static str {
    if v { "On" } else { "Off" }
}

pub fn controls_rows(model: &Model) -> Vec<Row> {
    let mut rows = vec![Row::header("Sound")];
    match &model.audio {
        Some(a) => {
            rows.push(Row {
                kind: RowKind::Slider {
                    value: Some(a.volume),
                    kind: SliderKind::Volume,
                },
                title: "Volume".into(),
                right: if a.muted {
                    "Muted".into()
                } else {
                    format!("{}%", a.volume)
                },
                act: run(Action::ToggleMute),
                ..Row::default()
            });
            rows.push(Row {
                title: "Mute".into(),
                right: on_off(a.muted).into(),
                active: a.muted,
                act: run(Action::ToggleMute),
                ..Row::default()
            });
            for d in &a.outputs {
                rows.push(Row {
                    title: d.name.clone(),
                    right: if d.active { "In use" } else { "" }.into(),
                    active: d.active,
                    act: run(Action::SetAudioOutput(d.id)),
                    ..Row::default()
                });
            }
            match a.mic_muted {
                Some(m) => rows.push(Row {
                    title: "Microphone".into(),
                    right: match (m, a.mic_in_use) {
                        (true, _) => "Muted",
                        (false, true) => "On, in use",
                        (false, false) => "On",
                    }
                    .into(),
                    active: a.mic_in_use && !m,
                    act: run(Action::ToggleMicMute),
                    ..Row::default()
                }),
                None => rows.push(Row::note("No microphone", false)),
            }
        }
        None => rows.push(Row::note("Sound is not available", false)),
    }

    if let Some(b) = model.brightness {
        rows.push(Row::header("Screen"));
        rows.push(Row {
            kind: RowKind::Slider {
                value: Some(b),
                kind: SliderKind::Brightness,
            },
            title: "Brightness".into(),
            right: format!("{b}%"),
            ..Row::default()
        });
    }

    rows.push(Row::header("Network"));
    match &model.network {
        Some(n) => {
            if n.wired {
                rows.push(Row::note("Cable connected", false));
            }
            if let Some(on) = n.wifi_enabled {
                rows.push(Row {
                    title: "Wi-Fi".into(),
                    right: on_off(on).into(),
                    act: run(Action::ToggleWifi),
                    ..Row::default()
                });
                if on {
                    for w in n.networks.iter().take(30) {
                        let can = w.known || !w.secured;
                        rows.push(Row {
                            title: w.ssid.clone(),
                            sub: match (w.active, w.known, w.secured) {
                                (true, ..) => "Connected",
                                (false, true, _) => "Saved",
                                (false, false, true) => "Needs a password: set it up once",
                                (false, false, false) => "Open network",
                            }
                            .into(),
                            right: format!("{}%", w.signal.min(100)),
                            active: w.active,
                            act: if can && !w.active {
                                run(Action::ConnectWifi(w.ssid.clone()))
                            } else {
                                Act::None
                            },
                            ..Row::default()
                        });
                    }
                    if n.networks.is_empty() {
                        rows.push(Row::note("No networks found yet", false));
                    }
                }
            } else if !n.wired {
                rows.push(Row::note("Not connected", false));
            }
        }
        None => rows.push(Row::note("Network state is not available", false)),
    }

    rows.push(Row::header("Bluetooth"));
    match &model.bluetooth {
        Some(b) => {
            rows.push(Row {
                title: "Bluetooth".into(),
                right: on_off(b.enabled).into(),
                act: run(Action::ToggleBluetooth),
                ..Row::default()
            });
            if b.enabled {
                for d in b.devices.iter().take(30) {
                    let state = if d.connected {
                        "Connected"
                    } else {
                        "Not connected"
                    };
                    rows.push(Row {
                        title: d.name.clone(),
                        sub: d
                            .battery
                            .map_or(state.into(), |p| format!("{state}, battery {p}%")),
                        right: if d.connected { "Disconnect" } else { "Connect" }.into(),
                        active: d.connected,
                        act: run(Action::ToggleBluetoothDevice(d.address.clone())),
                        ..Row::default()
                    });
                }
            }
        }
        None => rows.push(Row::note("No Bluetooth adapter", false)),
    }

    if let Some(m) = &model.media {
        rows.push(Row::header("Now playing"));
        rows.push(Row::note(
            if m.artist.is_empty() {
                m.title.clone()
            } else {
                format!("{}, {}", m.title, m.artist)
            },
            false,
        ));
        let mut cells = Vec::new();
        if m.can_previous {
            cells.push(cell("Previous", run(Action::MediaPrevious)));
        }
        cells.push(cell(
            if m.playing { "Pause" } else { "Play" },
            run(Action::MediaPlayPause),
        ));
        if m.can_next {
            cells.push(cell("Next", run(Action::MediaNext)));
        }
        rows.push(Row::cells("", cells));
    }
    rows
}

pub fn notification_rows(model: &Model) -> Vec<Row> {
    let mut rows = vec![Row {
        title: "Do not disturb".into(),
        right: on_off(model.do_not_disturb).into(),
        active: model.do_not_disturb,
        act: run(Action::ToggleDoNotDisturb),
        ..Row::default()
    }];
    if model.history.is_empty() {
        rows.push(Row::note("No notifications", false));
        return rows;
    }
    rows.push(Row {
        title: "Clear all".into(),
        act: run(Action::DismissNotifications),
        ..Row::default()
    });
    rows.push(Row::header("History"));
    for n in model.history.iter().take(100) {
        rows.push(Row {
            title: n.summary.clone(),
            sub: if n.body.is_empty() {
                n.app.clone()
            } else {
                format!("{}: {}", n.app, n.body)
            },
            critical: n.urgency == Urgency::Critical,
            act: if n.has_default_action {
                Act::Close(vec![Action::ActivateNotification(n.id)])
            } else {
                Act::None
            },
            delete: run(Action::DismissNotification(n.id)),
            ..Row::default()
        });
        if !n.actions.is_empty() {
            let cells = n
                .actions
                .iter()
                .take(3)
                .map(|(key, label)| {
                    cell(
                        label.clone(),
                        run(Action::InvokeNotification {
                            id: n.id,
                            key: key.clone(),
                        }),
                    )
                })
                .collect();
            rows.push(Row::cells("", cells));
        }
    }
    rows
}

pub fn session_rows() -> Vec<Row> {
    let item = |title: &str, act: Act| Row {
        title: title.into(),
        act,
        ..Row::default()
    };
    vec![
        item("Lock", Act::Close(vec![Action::Lock])),
        item("Suspend", Act::Close(vec![Action::Suspend])),
        item("Log out", Act::Confirm(Action::Quit)),
        item("Reboot", Act::Confirm(Action::Reboot)),
        item("Power off", Act::Confirm(Action::PowerOff)),
    ]
}

fn set(key: &str, value: impl ToString) -> Act {
    run(Action::SetConfig {
        key: key.into(),
        value: value.to_string(),
    })
}

fn choice(title: &str, key: &str, options: &[(&str, &str)], current: &str) -> Row {
    Row::cells(
        title,
        options
            .iter()
            .map(|(value, label)| Cell {
                label: (*label).into(),
                selected: *value == current,
                act: set(key, value),
                swatch: None,
            })
            .collect(),
    )
}

fn numbers(title: &str, key: &str, options: &[i32], current: i32) -> Row {
    let mut values = options.to_vec();
    if !values.contains(&current) {
        values.push(current);
        values.sort_unstable();
    }
    let cells = values
        .iter()
        .map(|v| Cell {
            label: v.to_string(),
            selected: *v == current,
            act: set(key, v),
            swatch: None,
        })
        .collect();
    Row::cells(title, cells)
}

fn toggle(title: &str, key: &str, current: bool) -> Row {
    Row {
        title: title.into(),
        right: on_off(current).into(),
        active: current,
        act: set(key, !current),
        ..Row::default()
    }
}

pub fn settings_rows(model: &Model) -> Vec<Row> {
    let c = &model.config;
    let mut rows = Vec::new();
    if !model.config_errors.is_empty() {
        rows.push(Row::header("Problems in the config file"));
        rows.extend(
            model
                .config_errors
                .iter()
                .take(20)
                .map(|e| Row::note(e.clone(), true)),
        );
        rows.push(Row {
            title: "Reload the config file".into(),
            act: run(Action::ReloadConfig),
            ..Row::default()
        });
    }
    rows.push(Row::header("Appearance"));
    let schemes = SCHEMES
        .iter()
        .map(|s| Cell {
            label: s.name.into(),
            selected: s.id == c.theme.scheme,
            act: run(Action::SetScheme(s.id.into())),
            swatch: Some([s.colors[0], s.colors[4], s.colors[6]].map(Rgba::hex)),
        })
        .collect();
    rows.push(Row::cells("Colour scheme", schemes));
    rows.push(choice(
        "Motion",
        "theme.motion",
        &[("full", "Full"), ("reduced", "Reduced"), ("off", "Off")],
        match c.theme.motion {
            Motion::Full => "full",
            Motion::Reduced => "reduced",
            Motion::Off => "off",
        },
    ));
    rows.push(choice(
        "Density",
        "theme.density",
        &[
            ("compact", "Compact"),
            ("standard", "Standard"),
            ("comfortable", "Comfortable"),
        ],
        match c.theme.density {
            Density::Compact => "compact",
            Density::Standard => "standard",
            Density::Comfortable => "comfortable",
        },
    ));
    rows.push(numbers(
        "Text size (percent)",
        "theme.text-size",
        &[100, 112, 125, 150],
        c.theme.text_size as i32,
    ));
    rows.push(Row::header("Windows"));
    rows.push(numbers(
        "Space between windows",
        "general.inner-gap",
        &[0, 4, 8, 12, 16],
        c.general.inner_gap,
    ));
    rows.push(numbers(
        "Space at the screen edge",
        "general.outer-gap",
        &[0, 4, 8, 12, 16],
        c.general.outer_gap,
    ));
    rows.push(numbers(
        "Window border width",
        "general.border",
        &[0, 1, 2, 3, 4],
        c.general.border,
    ));
    rows.push(toggle(
        "Focus follows the mouse",
        "general.focus-follows-mouse",
        c.general.focus_follows_mouse,
    ));
    rows.push(Row::header("Bar"));
    let b = &c.bar;
    for (title, key, v) in [
        ("Window title", "bar.window-title", b.window_title),
        ("Now playing", "bar.media", b.media),
        ("Volume", "bar.audio", b.audio),
        ("Network", "bar.network", b.network),
        ("Bluetooth", "bar.bluetooth", b.bluetooth),
        ("Battery", "bar.battery", b.battery),
        ("CPU and memory", "bar.telemetry", b.telemetry),
        ("24-hour clock", "bar.clock-24h", b.clock_24h),
        ("Seconds on the clock", "bar.seconds", b.seconds),
    ] {
        rows.push(toggle(title, key, v));
    }
    rows.push(Row::header("Gaming"));
    rows.push(toggle(
        "Send fullscreen frames straight to the display",
        "gaming.direct-scanout",
        c.gaming.direct_scanout,
    ));
    rows.push(toggle(
        "Hold notifications in fullscreen",
        "gaming.quiet-fullscreen",
        c.gaming.quiet_fullscreen,
    ));
    rows
}

pub fn help_rows(model: &Model) -> Vec<Row> {
    let mut groups: Vec<Vec<Row>> = vec![Vec::new(); TOPICS.len()];
    for b in &model.config.binds {
        if b.action == Action::None {
            continue;
        }
        let title = describe_action(&b.action);
        let group = &mut groups[topic(&b.action)];
        if let Some(same) = group.iter_mut().find(|r| r.title == title) {
            same.right.push_str(", ");
            same.right.push_str(&b.label);
            continue;
        }
        group.push(Row {
            title,
            right: b.label.clone(),
            ..Row::default()
        });
    }
    let mut rows = Vec::new();
    for (i, group) in groups.into_iter().enumerate() {
        if !group.is_empty() {
            rows.push(Row::header(TOPICS[i]));
            rows.extend(group);
        }
    }
    if rows.is_empty() {
        rows.push(Row::note("No key bindings are configured", false));
    }
    rows
}

/// `4.2 GB`, `310 MB`.
pub fn kib(v: u64) -> String {
    if v >= 1 << 20 {
        format!("{:.1} GB", v as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} MB", v >> 10)
    }
}

pub fn process_rows(model: &Model, by_memory: bool) -> Vec<Row> {
    let mut rows = vec![Row::cells(
        "Processes",
        vec![
            Cell {
                label: "Sort by CPU".into(),
                selected: !by_memory,
                ..Cell::default()
            },
            Cell {
                label: "Sort by memory".into(),
                selected: by_memory,
                ..Cell::default()
            },
        ],
    )];
    let Some(t) = &model.telemetry else {
        rows.push(Row::note("Reading...", false));
        return rows;
    };
    let mut procs: Vec<_> = t.processes.iter().collect();
    if by_memory {
        procs.sort_by(|a, b| b.mem_kib.cmp(&a.mem_kib).then(a.pid.cmp(&b.pid)));
    } else {
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(a.pid.cmp(&b.pid)));
    }
    if procs.is_empty() {
        rows.push(Row::note("Process list: N/A", false));
    }
    for p in procs.into_iter().take(40) {
        let icon = app_for(&model.apps, &p.name).and_then(|a| a.icon.clone());
        rows.push(Row {
            title: p.name.clone(),
            right: format!("{:.1}%  ·  {}", p.cpu, kib(p.mem_kib)),
            icon,
            ..Row::default()
        });
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use aerolith_config::Config;

    /// Every key and value the settings panel offers must be one the config
    /// file accepts.
    #[test]
    fn every_settings_action_can_be_saved() {
        let dir = std::env::temp_dir().join(format!("aerolith-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("aerolith.toml");
        let mut saved = 0;
        for row in settings_rows(&Model::default()) {
            let mut acts = vec![row.act];
            if let RowKind::Cells(cells) = row.kind {
                acts.extend(cells.into_iter().map(|c| c.act));
            }
            for act in acts {
                let Act::Do(actions) = act else { continue };
                for action in actions {
                    let (key, value) = match action {
                        Action::SetConfig { key, value } => (key, value),
                        Action::SetScheme(id) => ("theme.scheme".into(), id),
                        Action::ReloadConfig => continue,
                        other => panic!("unexpected action in settings: {other:?}"),
                    };
                    let result = Config::set(&file, &key, &value);
                    assert_eq!(result, Ok(()), "{key} = {value}");
                    saved += 1;
                }
            }
        }
        assert!(saved > 30, "only {saved} settings were checked");
        let _ = std::fs::remove_dir_all(dir);
    }
}
