//! Everything the user can make the desktop do. Key bindings, the launcher,
//! clicks on the shell and `aerolith-wm msg` all produce an [`Action`].

use crate::{WindowId, WorkspaceId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// Modal shell surfaces. At most one is open, on the focused output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Panel {
    /// Search and launch apps, windows and actions.
    Launcher,
    /// All workspaces and their windows.
    Overview,
    /// CPU, memory, processes.
    System,
    /// Volume, network, Bluetooth, brightness, media.
    Controls,
    /// Past notifications.
    Notifications,
    /// Lock, suspend, log out, reboot, power off.
    Session,
    Settings,
    /// Key bindings.
    Help,
}

/// Written in the config and on the command line as words:
/// `spawn foot`, `focus left`, `workspace 3`, `move-to-workspace 3`,
/// `panel launcher`, `volume +5`. See `Action::parse`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", content = "with", rename_all = "kebab-case")]
pub enum Action {
    /// Run a command line through `sh -c`.
    Spawn(String),
    /// Start a desktop entry by id, for example `org.mozilla.firefox`.
    LaunchApp(String),

    CloseWindow,
    CloseWindowById(WindowId),
    FocusWindow(WindowId),
    /// From the overview: the workspace in view stays the same.
    SendWindow {
        id: WindowId,
        workspace: WorkspaceId,
    },
    Focus(Direction),
    FocusNext,
    FocusPrevious,
    /// Focus the window used before this one.
    FocusLast,
    Move(Direction),
    /// Grow or shrink the focused window, in percent of the output.
    ResizeWidth(i32),
    ResizeHeight(i32),
    ToggleFloating,
    ToggleFullscreen,
    /// Fill the workspace but keep the bar.
    ToggleMaximize,
    /// Turn the split around the focused window.
    ToggleSplit,
    /// Next layout for this workspace.
    CycleLayout,

    Workspace(WorkspaceId),
    WorkspaceNext,
    WorkspacePrevious,
    /// Go back to the workspace shown before.
    WorkspaceLast,
    /// Send the focused window there and stay here.
    MoveToWorkspace(WorkspaceId),
    /// Send the focused window there and follow it.
    TakeToWorkspace(WorkspaceId),
    FocusOutput(Direction),
    MoveToOutput(Direction),

    /// Open or close the hatch, the place for parked windows.
    ToggleHatch,
    /// Park the focused window in the hatch, or take it out again.
    ParkWindow,

    /// Open a panel, or close it when it is open already.
    Panel(Panel),
    ClosePanel,
    DismissNotifications,
    /// Click a notification: run its default action.
    ActivateNotification(u32),
    DismissNotification(u32),
    InvokeNotification {
        id: u32,
        key: String,
    },
    ToggleDoNotDisturb,

    /// Percent points, relative.
    Volume(i32),
    SetVolume(u32),
    ToggleMute,
    ToggleMicMute,
    /// Default output device by id.
    SetAudioOutput(u32),
    Brightness(i32),
    SetBrightness(u32),
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
    ToggleWifi,
    ToggleBluetooth,
    /// Connect to a known network or to an open one, by SSID.
    ConnectWifi(String),
    /// Connect or disconnect a paired device by address.
    ToggleBluetoothDevice(String),

    /// Picture of the focused output, saved and copied.
    Screenshot,
    /// Picture of the focused window.
    ScreenshotWindow,
    /// Drag a rectangle first.
    ScreenshotRegion,

    Lock,
    Suspend,
    Reboot,
    PowerOff,
    /// End the session.
    Quit,
    /// Displays off until the next input.
    DisplaysOff,

    /// Colour scheme by id; saved to the config.
    SetScheme(String),
    /// Change one config key, for example `theme.motion` to `"off"`; saved.
    SetConfig {
        key: String,
        value: String,
    },
    ReloadConfig,
    /// Switch to a virtual terminal.
    SwitchVt(i32),
    /// Does nothing; unbinds a default key.
    None,
}
