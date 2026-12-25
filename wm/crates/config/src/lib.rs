//! `~/.config/aerolith/aerolith.toml`. Every key is optional.

mod defaults;

use aerolith_types::{Action, WorkspaceId};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub general: General,
    pub input: Input,
    /// By connector name (`DP-1`) or by description.
    pub outputs: BTreeMap<String, Output>,
    pub theme: Theme,
    pub bar: Bar,
    pub desktop: Desktop,
    pub gaming: Gaming,
    pub idle: Idle,
    pub notifications: Notifications,
    /// Defaults merged with the user's; a user binding replaces the default for the same keys.
    pub binds: Vec<Bind>,
    pub rules: Vec<Rule>,
    /// Command lines started once per session.
    pub autostart: Vec<String>,
    /// Set for everything the compositor starts.
    pub env: BTreeMap<String, String>,
    pub workspace_names: BTreeMap<WorkspaceId, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutName {
    Dwindle,
    Master,
}

#[derive(Debug, Clone, PartialEq)]
pub struct General {
    pub layout: LayoutName,
    pub inner_gap: i32,
    pub outer_gap: i32,
    pub smart_gaps: bool,
    pub border: i32,
    pub focus_follows_mouse: bool,
    /// Always-present workspaces.
    pub workspaces: u32,
    pub terminal: String,
    /// Ask before `quit`, `reboot` and `power-off` from a key binding.
    pub confirm_exit: bool,
    pub xwayland: bool,
    pub screenshot_dir: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccelProfile {
    Adaptive,
    Flat,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub kb_layout: String,
    pub kb_variant: String,
    pub kb_options: String,
    pub kb_model: String,
    pub repeat_rate: i32,
    pub repeat_delay: i32,
    pub numlock: bool,
    /// -1.0 to 1.0
    pub pointer_speed: f64,
    pub accel_profile: Option<AccelProfile>,
    pub natural_scroll: bool,
    pub scroll_factor: f64,
    pub touchpad_tap: bool,
    pub touchpad_natural_scroll: bool,
    pub touchpad_disable_while_typing: bool,
    pub cursor_theme: String,
    pub cursor_size: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub enabled: bool,
    /// Width, height, refresh in mHz (`None`: highest).
    pub mode: Option<(u16, u16, Option<u32>)>,
    /// `None`: chosen from the DPI.
    pub scale: Option<f64>,
    /// `None`: placed to the right of the previous one.
    pub position: Option<(i32, i32)>,
    /// 0, 90, 180, 270.
    pub rotate: u32,
    pub flipped: bool,
    pub vrr: Vrr,
    /// True black behind the shell.
    pub oled: bool,
    pub bar: bool,
    /// Workspaces that belong here.
    pub workspaces: Vec<WorkspaceId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vrr {
    Off,
    /// Only while a fullscreen window is shown.
    Fullscreen,
    On,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Full,
    Reduced,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Compact,
    Standard,
    Comfortable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// A Spectra scheme id.
    pub scheme: String,
    pub motion: Motion,
    pub density: Density,
    /// Percent: 100, 112, 125 or 150.
    pub text_size: u32,
    pub font_sans: String,
    pub font_mono: String,
    /// Role (`signal`, `text`, ...) to `#rrggbb`.
    pub palette: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarEdge {
    Top,
    Bottom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub enabled: bool,
    pub edge: BarEdge,
    pub window_title: bool,
    pub media: bool,
    pub audio: bool,
    pub network: bool,
    pub bluetooth: bool,
    pub battery: bool,
    /// CPU and memory; off by default because it needs a timer.
    pub telemetry: bool,
    pub clock_24h: bool,
    pub seconds: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Desktop {
    /// Draw the AEROLITH desktop.
    pub enabled: bool,
    /// Picture instead of the plain field behind it (PNG or JPEG).
    pub wallpaper: Option<PathBuf>,
    /// Pinned app ids; empty: the most used ones.
    pub apps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gaming {
    /// Let games that ask for it tear.
    pub tearing: bool,
    /// Hand fullscreen buffers straight to the display.
    pub direct_scanout: bool,
    /// Hold back notifications while a fullscreen window is shown.
    pub quiet_fullscreen: bool,
}

/// Seconds; 0 turns the step off.
#[derive(Debug, Clone, PartialEq)]
pub struct Idle {
    pub lock_after: u32,
    pub displays_off_after: u32,
    pub suspend_after: u32,
    pub lock_before_sleep: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Notifications {
    /// Run the built-in notification server.
    pub enabled: bool,
    pub timeout_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Mods {
    pub logo: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trigger {
    /// Keysym of the unshifted key.
    Key(u32),
    /// Evdev button code.
    Button(u32),
    WheelUp,
    WheelDown,
    /// The modifiers alone, pressed and released (`"Super"`).
    ModsOnly,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bind {
    pub mods: Mods,
    pub trigger: Trigger,
    pub action: Action,
    /// Runs again while held.
    pub repeat: bool,
    /// Works on the lock screen.
    pub locked: bool,
    /// As written, for the help panel: `Super+Shift+S`.
    pub label: String,
}

/// All given matchers must match. `*` is a wildcard; case-insensitive.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rule {
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub workspace: Option<WorkspaceId>,
    pub floating: Option<bool>,
    pub size: Option<(i32, i32)>,
    pub fullscreen: Option<bool>,
    pub parked: bool,
    pub no_focus: bool,
    pub tearing: Option<bool>,
}

/// A problem in plain English with the line it is on.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub line: Option<usize>,
    pub message: String,
}

#[allow(unused_variables)]
impl Config {
    /// `$XDG_CONFIG_HOME/aerolith/aerolith.toml`.
    pub fn default_path() -> PathBuf {
        todo!()
    }
    /// Never fails: a wrong value is reported and replaced by its default, a
    /// file that is not TOML gives the defaults and one problem. A missing
    /// file is no problem.
    pub fn load(path: &Path) -> (Config, Vec<Problem>) {
        todo!()
    }
    pub fn parse(text: &str) -> (Config, Vec<Problem>) {
        todo!()
    }
    /// The commented example file, also used on first start.
    pub fn example() -> &'static str {
        todo!()
    }
    /// Changes one key (`theme.scheme`) in the file and keeps comments and
    /// order. Refuses unknown keys and invalid values. Writes atomically.
    pub fn set(path: &Path, key: &str, value: &str) -> Result<(), String> {
        todo!()
    }
    /// Merged result of all rules that match, later ones win.
    pub fn rule_for(&self, app_id: &str, title: &str) -> Rule {
        todo!()
    }
}

/// `focus left`, `spawn foot -e htop`. The error says what was expected.
#[allow(unused_variables)]
pub fn parse_action(text: &str) -> Result<Action, String> {
    todo!()
}

/// What an action does, for the help panel and the launcher: `Focus the window on the left`.
#[allow(unused_variables)]
pub fn describe_action(action: &Action) -> String {
    todo!()
}
