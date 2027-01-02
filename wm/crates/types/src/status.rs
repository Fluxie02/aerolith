//! State reported by the system services. `Option::None` means unknown or
//! absent and is never shown as zero.

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// From the services thread to the compositor. Sent only when something changed.
#[derive(Debug, Clone, PartialEq)]
pub enum ServiceEvent {
    Audio(Option<Audio>),
    Battery(Option<Battery>),
    Network(Option<Network>),
    Bluetooth(Option<Bluetooth>),
    Media(Option<Media>),
    /// Percent of the built-in display.
    Brightness(Option<u32>),
    /// Only while telemetry is requested.
    Telemetry(Telemetry),
    Apps(Arc<Vec<App>>),
    Notify(Notification),
    /// Closed by the application that sent it.
    NotificationClosed(u32),
    /// logind is about to suspend (`true`) or has resumed (`false`).
    Sleep(bool),
    /// logind asks the session to lock or unlock.
    LockSession,
    /// A command failed; plain-English text for the user.
    Failed(String),
}

/// From the compositor to the services thread. Never blocks the sender.
#[derive(Debug, Clone, PartialEq)]
pub enum ServiceCommand {
    AdjustVolume(i32),
    SetVolume(u32),
    ToggleMute,
    ToggleMicMute,
    SetAudioOutput(u32),
    AdjustBrightness(i32),
    SetBrightness(u32),
    MediaPlayPause,
    MediaNext,
    MediaPrevious,
    ToggleWifi,
    ConnectWifi(String),
    /// Scan while the controls panel is open.
    ScanWifi(bool),
    ToggleBluetooth,
    ToggleBluetoothDevice(String),
    /// What to sample from now on.
    Telemetry(Watch),
    /// Tell the sender which action was picked. Key `default` is a click on the body.
    NotificationAction {
        id: u32,
        key: String,
    },
    /// `expired` or dismissed by the user.
    NotificationClosed {
        id: u32,
        expired: bool,
    },
    Suspend,
    Reboot,
    PowerOff,
    /// The lock is up: logind may go on suspending.
    LockReady,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Audio {
    /// Percent; may exceed 100.
    pub volume: u32,
    pub muted: bool,
    /// `None` without a microphone.
    pub mic_muted: Option<bool>,
    /// An application records from the microphone.
    pub mic_in_use: bool,
    pub outputs: Vec<AudioDevice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioDevice {
    pub id: u32,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub percent: u32,
    pub charging: bool,
    /// Until empty or full.
    pub minutes_left: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Network {
    pub wired: bool,
    /// `None` without a Wi-Fi adapter.
    pub wifi_enabled: Option<bool>,
    /// Connected network.
    pub ssid: Option<String>,
    /// Signal of the connected network, percent.
    pub signal: Option<u32>,
    /// Strongest first, without duplicates.
    pub networks: Vec<WifiNetwork>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u32,
    pub secured: bool,
    /// Saved: connecting needs no password.
    pub known: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bluetooth {
    pub enabled: bool,
    /// Paired devices.
    pub devices: Vec<BluetoothDevice>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BluetoothDevice {
    pub address: String,
    pub name: String,
    pub connected: bool,
    pub battery: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub player: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_next: bool,
    pub can_previous: bool,
}

/// What shows the system load now. Each step needs more than the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Watch {
    #[default]
    Nothing,
    /// CPU and memory.
    Bar,
    /// Also the GPU.
    Desktop,
    /// Also the process list, and more often.
    Panel,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Telemetry {
    /// Percent per core.
    pub cores: Vec<f32>,
    pub cpu: f32,
    pub mem_used_kib: u64,
    pub mem_total_kib: u64,
    pub swap_used_kib: u64,
    pub swap_total_kib: u64,
    pub cpu_temp_c: Option<f32>,
    pub gpu_percent: Option<f32>,
    pub gpu_temp_c: Option<f32>,
    /// Bytes per second over all physical interfaces.
    pub net_down: u64,
    pub net_up: u64,
    /// Highest CPU first, at most 40; empty unless requested.
    pub processes: Vec<Process>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Process {
    pub pid: i32,
    pub name: String,
    pub cpu: f32,
    pub mem_kib: u64,
}

/// A desktop entry that should be shown to the user.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct App {
    /// File name without `.desktop`.
    pub id: String,
    pub name: String,
    /// `GenericName` or `Comment`.
    pub description: String,
    pub keywords: Vec<String>,
    /// Command line with field codes removed.
    pub exec: String,
    pub terminal: bool,
    /// Matches a window's app id when it differs from `id`.
    pub wm_class: Option<String>,
    /// Resolved icon file (PNG or SVG).
    pub icon: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Notification {
    pub id: u32,
    pub app: String,
    pub summary: String,
    /// Markup already removed.
    pub body: String,
    pub urgency: Urgency,
    /// Key and label, without `default`.
    pub actions: Vec<(String, String)>,
    pub has_default_action: bool,
    /// Milliseconds; `None` never expires.
    pub timeout_ms: Option<u32>,
    /// Do not keep it in the history.
    pub transient: bool,
}
