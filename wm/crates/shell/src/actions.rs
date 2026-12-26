//! Plain-English names of actions, and which of them the launcher offers.

use aerolith_types::{Action, Panel};

/// The only place that names an action.
pub fn action_name(action: &Action) -> String {
    aerolith_config::describe_action(action)
}

/// Other words a user may type for an action.
pub fn keywords(action: &Action) -> String {
    use Action::*;
    match action {
        Panel(p) => panel_name(*p).into(),
        Screenshot | ScreenshotWindow | ScreenshotRegion => "screenshot".into(),
        PowerOff => "power off shutdown".into(),
        Reboot => "reboot restart".into(),
        Quit => "log out quit exit".into(),
        Suspend => "suspend sleep".into(),
        Workspace(n) => format!("workspace {n}"),
        ToggleFullscreen => "fullscreen".into(),
        ToggleMaximize => "maximize".into(),
        ToggleFloating => "floating".into(),
        ToggleWifi => "wifi".into(),
        ToggleDoNotDisturb => "do not disturb".into(),
        _ => String::new(),
    }
}

pub fn panel_name(panel: Panel) -> &'static str {
    match panel {
        Panel::Launcher => "Search",
        Panel::Overview => "Windows",
        Panel::System => "System monitor",
        Panel::Controls => "Controls",
        Panel::Notifications => "Notifications",
        Panel::Session => "Session",
        Panel::Settings => "Settings",
        Panel::Help => "Keyboard help",
    }
}

/// Help topics, in the order they are listed.
pub const TOPICS: [&str; 7] = [
    "Apps and panels",
    "Windows",
    "Workspaces and displays",
    "Hatch",
    "Sound, media and screen",
    "Session",
    "Other",
];

pub fn topic(action: &Action) -> usize {
    use Action::*;
    match action {
        Spawn(_) | LaunchApp(_) | Panel(_) | ClosePanel => 0,
        CloseWindow
        | CloseWindowById(_)
        | FocusWindow(_)
        | SendWindow { .. }
        | Focus(_)
        | FocusNext
        | FocusPrevious
        | FocusLast
        | Move(_)
        | ResizeWidth(_)
        | ResizeHeight(_)
        | ToggleFloating
        | ToggleFullscreen
        | ToggleMaximize
        | ToggleSplit
        | CycleLayout => 1,
        Workspace(_) | WorkspaceNext | WorkspacePrevious | WorkspaceLast | MoveToWorkspace(_)
        | TakeToWorkspace(_) | FocusOutput(_) | MoveToOutput(_) => 2,
        ToggleHatch | ParkWindow => 3,
        Volume(_) | SetVolume(_) | ToggleMute | ToggleMicMute | SetAudioOutput(_)
        | Brightness(_) | SetBrightness(_) | MediaPlayPause | MediaNext | MediaPrevious
        | Screenshot | ScreenshotWindow | ScreenshotRegion => 4,
        Lock | Suspend | Reboot | PowerOff | Quit | DisplaysOff => 5,
        _ => 6,
    }
}

/// Actions that make sense picked from the launcher.
pub fn launcher_actions(workspaces: u32) -> Vec<Action> {
    use Action::*;
    let mut v: Vec<Action> = [
        aerolith_types::Panel::Settings,
        aerolith_types::Panel::Overview,
        aerolith_types::Panel::System,
        aerolith_types::Panel::Controls,
        aerolith_types::Panel::Notifications,
        aerolith_types::Panel::Session,
        aerolith_types::Panel::Help,
    ]
    .into_iter()
    .map(Action::Panel)
    .collect();
    v.extend([
        Lock,
        Quit,
        Reboot,
        PowerOff,
        Screenshot,
        ScreenshotWindow,
        ScreenshotRegion,
        CloseWindow,
        ToggleFloating,
        ToggleFullscreen,
        ToggleMaximize,
        ToggleSplit,
        CycleLayout,
        ToggleHatch,
        ParkWindow,
        ToggleMute,
        ToggleMicMute,
        MediaPlayPause,
        MediaNext,
        MediaPrevious,
        ToggleDoNotDisturb,
        DismissNotifications,
        ToggleWifi,
        ToggleBluetooth,
        Suspend,
        DisplaysOff,
        ReloadConfig,
    ]);
    v.extend((1..=workspaces.min(20)).map(Workspace));
    v
}
