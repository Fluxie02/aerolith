//! Actions as words: parsing, formatting and describing them.

use aerolith_types::{Action, Direction, Panel};
use std::str::FromStr;

const DIRECTIONS: [(&str, Direction); 4] = [
    ("left", Direction::Left),
    ("right", Direction::Right),
    ("up", Direction::Up),
    ("down", Direction::Down),
];

const PANELS: [(&str, Panel); 8] = [
    ("launcher", Panel::Launcher),
    ("overview", Panel::Overview),
    ("system", Panel::System),
    ("controls", Panel::Controls),
    ("notifications", Panel::Notifications),
    ("session", Panel::Session),
    ("settings", Panel::Settings),
    ("help", Panel::Help),
];

/// Actions that take no argument.
fn plain() -> [(&'static str, Action); 36] {
    use Action as A;
    [
        ("close-window", A::CloseWindow),
        ("focus-next", A::FocusNext),
        ("focus-previous", A::FocusPrevious),
        ("focus-last", A::FocusLast),
        ("toggle-floating", A::ToggleFloating),
        ("toggle-fullscreen", A::ToggleFullscreen),
        ("toggle-maximize", A::ToggleMaximize),
        ("toggle-split", A::ToggleSplit),
        ("cycle-layout", A::CycleLayout),
        ("workspace-next", A::WorkspaceNext),
        ("workspace-previous", A::WorkspacePrevious),
        ("workspace-last", A::WorkspaceLast),
        ("toggle-hatch", A::ToggleHatch),
        ("park-window", A::ParkWindow),
        ("close-panel", A::ClosePanel),
        ("dismiss-notifications", A::DismissNotifications),
        ("toggle-do-not-disturb", A::ToggleDoNotDisturb),
        ("toggle-mute", A::ToggleMute),
        ("toggle-mic-mute", A::ToggleMicMute),
        ("media-play-pause", A::MediaPlayPause),
        ("media-next", A::MediaNext),
        ("media-previous", A::MediaPrevious),
        ("toggle-wifi", A::ToggleWifi),
        ("toggle-bluetooth", A::ToggleBluetooth),
        ("screenshot", A::Screenshot),
        ("screenshot-window", A::ScreenshotWindow),
        ("screenshot-region", A::ScreenshotRegion),
        ("lock", A::Lock),
        ("suspend", A::Suspend),
        ("reboot", A::Reboot),
        ("power-off", A::PowerOff),
        ("quit", A::Quit),
        ("displays-off", A::DisplaysOff),
        ("reload-config", A::ReloadConfig),
        ("none", A::None),
        // Also accept `close`, as people type it; `format_action` uses `close-window`.
        ("close", A::CloseWindow),
    ]
}

/// Verbs that need something after them, with an example of it.
const WITH_ARGUMENT: [(&str, &str); 28] = [
    ("spawn", "foot"),
    ("launch-app", "org.mozilla.firefox"),
    ("close-window-by-id", "3"),
    ("focus-window", "3"),
    ("send-window", "3 2"),
    ("focus", "left"),
    ("move", "left"),
    ("resize-width", "+5"),
    ("resize-height", "-5"),
    ("workspace", "3"),
    ("move-to-workspace", "3"),
    ("take-to-workspace", "3"),
    ("focus-output", "right"),
    ("move-to-output", "right"),
    ("panel", "launcher"),
    ("activate-notification", "4"),
    ("dismiss-notification", "4"),
    ("invoke-notification", "4 reply"),
    ("volume", "+5"),
    ("set-volume", "40"),
    ("set-audio-output", "52"),
    ("brightness", "-5"),
    ("set-brightness", "60"),
    ("connect-wifi", "HomeNetwork"),
    ("toggle-bluetooth-device", "AA:BB:CC:DD:EE:FF"),
    ("set-scheme", "limb"),
    ("set-config", "theme.motion off"),
    ("switch-vt", "2"),
];

/// If `text` starts with a double-quoted token, its content and what follows it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut chars = text.strip_prefix('"')?.char_indices();
    let mut out = String::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &text[i + 2..])),
            '\\' => match chars.next()?.1 {
                e @ ('"' | '\\') => out.push(e),
                e => {
                    out.push('\\');
                    out.push(e);
                }
            },
            c => out.push(c),
        }
    }
    None
}

fn needs_quotes(s: &str) -> bool {
    s.is_empty() || s.trim() != s || quoted(s).is_some_and(|(_, rest)| rest.is_empty())
}

fn escape(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn quote(s: &str) -> String {
    if needs_quotes(s) {
        escape(s)
    } else {
        s.to_string()
    }
}

/// Undoes [`quote`]. Quotes that a shell command needs (`"/opt/My App/run"`)
/// are left alone, because `quote` would never have added them.
fn unquote(s: &str) -> String {
    match quoted(s) {
        Some((inner, "")) if needs_quotes(&inner) => inner,
        _ => s.to_string(),
    }
}

/// `focus left`, `spawn foot -e htop`. The error says what was expected.
pub fn parse_action(text: &str) -> Result<Action, String> {
    use Action as A;
    let text = text.trim();
    let (verb, rest) = text
        .split_once(char::is_whitespace)
        .map_or((text, ""), |(v, r)| (v, r.trim()));
    if verb.is_empty() {
        return Err("expected an action, for example `spawn foot`".into());
    }
    if let Some((_, action)) = plain().into_iter().find(|(n, _)| *n == verb) {
        return if rest.is_empty() {
            Ok(action)
        } else {
            Err(format!("`{verb}` takes nothing after it, found `{rest}`"))
        };
    }
    let Some((_, example)) = WITH_ARGUMENT.iter().find(|(n, _)| *n == verb) else {
        let plain = plain();
        let all = plain
            .iter()
            .map(|(n, _)| *n)
            .chain(WITH_ARGUMENT.iter().map(|(n, _)| *n));
        let hint = crate::read::closest(verb, all)
            .map(|s| format!(", did you mean `{s}`?"))
            .unwrap_or_default();
        return Err(format!("unknown action `{verb}`{hint}"));
    };
    let expected = || format!("expected `{verb} {example}`, found `{text}`");
    if rest.is_empty() {
        return Err(expected());
    }
    fn num<T: FromStr>(s: &str) -> Option<T> {
        s.parse().ok()
    }
    let dir = || DIRECTIONS.iter().find(|d| d.0 == rest).map(|d| d.1);
    let workspace = || num::<u32>(rest).filter(|&n| n >= 1);
    let action = match verb {
        "spawn" => Some(A::Spawn(unquote(rest))),
        "launch-app" => Some(A::LaunchApp(unquote(rest))),
        "close-window-by-id" => num(rest).map(A::CloseWindowById),
        "focus-window" => num(rest).map(A::FocusWindow),
        "send-window" => rest.split_once(' ').and_then(|(id, to)| {
            let workspace = num::<u32>(to.trim()).filter(|&n| n >= 1)?;
            Some(A::SendWindow {
                id: num(id)?,
                workspace,
            })
        }),
        "focus" => dir().map(A::Focus),
        "move" => dir().map(A::Move),
        "resize-width" => num(rest).map(A::ResizeWidth),
        "resize-height" => num(rest).map(A::ResizeHeight),
        "workspace" => workspace().map(A::Workspace),
        "move-to-workspace" => workspace().map(A::MoveToWorkspace),
        "take-to-workspace" => workspace().map(A::TakeToWorkspace),
        "focus-output" => dir().map(A::FocusOutput),
        "move-to-output" => dir().map(A::MoveToOutput),
        "panel" => PANELS.iter().find(|p| p.0 == rest).map(|p| A::Panel(p.1)),
        "activate-notification" => num(rest).map(A::ActivateNotification),
        "dismiss-notification" => num(rest).map(A::DismissNotification),
        "invoke-notification" => rest.split_once(char::is_whitespace).and_then(|(id, key)| {
            num(id).map(|id| A::InvokeNotification {
                id,
                key: unquote(key.trim()),
            })
        }),
        "volume" => num(rest).map(A::Volume),
        "set-volume" => num(rest).map(A::SetVolume),
        "set-audio-output" => num(rest).map(A::SetAudioOutput),
        "brightness" => num(rest).map(A::Brightness),
        "set-brightness" => num(rest).map(A::SetBrightness),
        "connect-wifi" => Some(A::ConnectWifi(unquote(rest))),
        "toggle-bluetooth-device" => Some(A::ToggleBluetoothDevice(unquote(rest))),
        "set-scheme" => Some(A::SetScheme(unquote(rest))),
        "set-config" => {
            let split = match quoted(rest) {
                Some((key, value)) if value.starts_with(char::is_whitespace) => Some((key, value)),
                _ => rest
                    .split_once(char::is_whitespace)
                    .map(|(k, v)| (k.to_string(), v)),
            };
            split.map(|(key, value)| A::SetConfig {
                key,
                value: unquote(value.trim()),
            })
        }
        "switch-vt" => num(rest).map(A::SwitchVt),
        _ => None,
    };
    action.ok_or_else(expected)
}

/// The words that [`parse_action`] turns back into `action`.
pub fn format_action(action: &Action) -> String {
    use Action as A;
    if let Some((name, _)) = plain().into_iter().find(|(_, a)| a == action) {
        return name.to_string();
    }
    let dir = |d: &Direction| DIRECTIONS.iter().find(|x| x.1 == *d).map_or("", |x| x.0);
    match action {
        A::Spawn(s) => format!("spawn {}", quote(s)),
        A::LaunchApp(s) => format!("launch-app {}", quote(s)),
        A::CloseWindowById(n) => format!("close-window-by-id {n}"),
        A::FocusWindow(n) => format!("focus-window {n}"),
        A::SendWindow { id, workspace } => format!("send-window {id} {workspace}"),
        A::Focus(d) => format!("focus {}", dir(d)),
        A::Move(d) => format!("move {}", dir(d)),
        A::ResizeWidth(n) => format!("resize-width {n:+}"),
        A::ResizeHeight(n) => format!("resize-height {n:+}"),
        A::Workspace(n) => format!("workspace {n}"),
        A::MoveToWorkspace(n) => format!("move-to-workspace {n}"),
        A::TakeToWorkspace(n) => format!("take-to-workspace {n}"),
        A::FocusOutput(d) => format!("focus-output {}", dir(d)),
        A::MoveToOutput(d) => format!("move-to-output {}", dir(d)),
        A::Panel(p) => format!(
            "panel {}",
            PANELS.iter().find(|x| x.1 == *p).map_or("", |x| x.0)
        ),
        A::ActivateNotification(n) => format!("activate-notification {n}"),
        A::DismissNotification(n) => format!("dismiss-notification {n}"),
        A::InvokeNotification { id, key } => format!("invoke-notification {id} {}", quote(key)),
        A::Volume(n) => format!("volume {n:+}"),
        A::SetVolume(n) => format!("set-volume {n}"),
        A::SetAudioOutput(n) => format!("set-audio-output {n}"),
        A::Brightness(n) => format!("brightness {n:+}"),
        A::SetBrightness(n) => format!("set-brightness {n}"),
        A::ConnectWifi(s) => format!("connect-wifi {}", quote(s)),
        A::ToggleBluetoothDevice(s) => format!("toggle-bluetooth-device {}", quote(s)),
        A::SetScheme(s) => format!("set-scheme {}", quote(s)),
        A::SetConfig { key, value } => {
            let key = if key.contains(char::is_whitespace) || key.starts_with('"') {
                escape(key)
            } else {
                key.clone()
            };
            format!("set-config {key} {}", quote(value))
        }
        A::SwitchVt(n) => format!("switch-vt {n}"),
        // Everything else takes no argument and was found in `plain` above.
        _ => "none".to_string(),
    }
}

fn side(d: Direction) -> &'static str {
    match d {
        Direction::Left => "on the left",
        Direction::Right => "on the right",
        Direction::Up => "above",
        Direction::Down => "below",
    }
}

fn way(d: Direction) -> &'static str {
    match d {
        Direction::Left => "left",
        Direction::Right => "right",
        Direction::Up => "up",
        Direction::Down => "down",
    }
}

/// What an action does, for the help panel and the launcher: `Focus the window on the left`.
pub fn describe_action(action: &Action) -> String {
    use Action as A;
    // "Raise the volume by 5%" or "Lower the volume by 5%".
    let step = |n: i32, what: &str| {
        let verb = if n < 0 { "Lower" } else { "Raise" };
        format!("{verb} the {what} by {}%", n.unsigned_abs())
    };
    let fixed = match action {
        A::Spawn(cmd) => return format!("Run `{cmd}`"),
        A::LaunchApp(id) => return format!("Start {id}"),
        A::CloseWindow => "Close the focused window",
        A::CloseWindowById(n) => return format!("Close window {n}"),
        A::FocusWindow(n) => return format!("Focus window {n}"),
        A::SendWindow { id, workspace } => {
            return format!("Send window {id} to workspace {workspace}");
        }
        A::Focus(d) => return format!("Focus the window {}", side(*d)),
        A::FocusNext => "Focus the next window",
        A::FocusPrevious => "Focus the previous window",
        A::FocusLast => "Focus the window used before this one",
        A::Move(d) => return format!("Move the window {}", way(*d)),
        A::ResizeWidth(n) => {
            let how = if *n < 0 { "narrower" } else { "wider" };
            return format!("Make the window {}% {how}", n.unsigned_abs());
        }
        A::ResizeHeight(n) => {
            let how = if *n < 0 { "shorter" } else { "taller" };
            return format!("Make the window {}% {how}", n.unsigned_abs());
        }
        A::ToggleFloating => "Switch between floating and tiled",
        A::ToggleFullscreen => "Fill the whole screen, or go back",
        A::ToggleMaximize => "Fill the workspace but keep the bar, or go back",
        A::ToggleSplit => "Turn the split around the window",
        A::CycleLayout => "Change to the next layout",
        A::Workspace(n) => return format!("Show workspace {n}"),
        A::WorkspaceNext => "Show the next workspace",
        A::WorkspacePrevious => "Show the previous workspace",
        A::WorkspaceLast => "Go back to the last workspace",
        A::MoveToWorkspace(n) => return format!("Send the window to workspace {n}"),
        A::TakeToWorkspace(n) => return format!("Take the window to workspace {n}"),
        A::FocusOutput(d) => return format!("Focus the screen {}", side(*d)),
        A::MoveToOutput(d) => return format!("Move the window to the screen {}", side(*d)),
        A::ToggleHatch => "Open or close the hatch",
        A::ParkWindow => "Park the window in the hatch, or take it out",
        A::Panel(Panel::Launcher) => "Search and launch apps",
        A::Panel(Panel::Overview) => "Show all workspaces",
        A::Panel(Panel::System) => "Show CPU, memory and processes",
        A::Panel(Panel::Controls) => "Show sound, network and brightness controls",
        A::Panel(Panel::Notifications) => "Show past notifications",
        A::Panel(Panel::Session) => "Show lock, suspend and power options",
        A::Panel(Panel::Settings) => "Open settings",
        A::Panel(Panel::Help) => "Show the key bindings",
        A::ClosePanel => "Close the open panel",
        A::DismissNotifications => "Dismiss all notifications",
        A::ActivateNotification(n) => return format!("Open notification {n}"),
        A::DismissNotification(n) => return format!("Dismiss notification {n}"),
        A::InvokeNotification { id, key } => {
            return format!("Run `{key}` on notification {id}");
        }
        A::ToggleDoNotDisturb => "Turn do not disturb on or off",
        A::Volume(n) => return step(*n, "volume"),
        A::SetVolume(n) => return format!("Set the volume to {n}%"),
        A::ToggleMute => "Mute or unmute the sound",
        A::ToggleMicMute => "Mute or unmute the microphone",
        A::SetAudioOutput(n) => return format!("Play sound through device {n}"),
        A::Brightness(n) => return step(*n, "brightness"),
        A::SetBrightness(n) => return format!("Set the brightness to {n}%"),
        A::MediaPlayPause => "Play or pause media",
        A::MediaNext => "Next track",
        A::MediaPrevious => "Previous track",
        A::ToggleWifi => "Turn Wi-Fi on or off",
        A::ToggleBluetooth => "Turn Bluetooth on or off",
        A::ConnectWifi(ssid) => return format!("Connect to {ssid}"),
        A::ToggleBluetoothDevice(a) => return format!("Connect or disconnect {a}"),
        A::Screenshot => "Take a picture of the screen",
        A::ScreenshotWindow => "Take a picture of the window",
        A::ScreenshotRegion => "Take a picture of a region",
        A::Lock => "Lock the screen",
        A::Suspend => "Suspend the computer",
        A::Reboot => "Restart the computer",
        A::PowerOff => "Shut down the computer",
        A::Quit => "Log out",
        A::DisplaysOff => "Turn the displays off",
        A::SetScheme(s) => return format!("Use the {s} colour scheme"),
        A::SetConfig { key, value } => return format!("Set {key} to {value}"),
        A::ReloadConfig => "Reload the settings file",
        A::SwitchVt(n) => return format!("Switch to virtual terminal {n}"),
        A::None => "Do nothing",
    };
    fixed.to_string()
}
