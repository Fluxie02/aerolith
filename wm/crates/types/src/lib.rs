//! Types shared by every AEROLITH crate. No logic beyond small helpers, no I/O.

mod action;
mod status;
pub use action::*;
pub use status::*;

use serde::{Deserialize, Serialize};

/// Identifies a window for its whole life. Never reused within a session.
pub type WindowId = u64;

/// Workspaces are numbered from 1.
pub type WorkspaceId = u32;

/// Rectangle in global logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64
            && y >= self.y as f64
            && x < self.right() as f64
            && y < self.bottom() as f64
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.bottom() && o.y < self.bottom()
    }
    /// Shrinks every side by `n`; never below 1x1.
    pub fn inset(&self, n: i32) -> Rect {
        Rect::new(
            self.x + n,
            self.y + n,
            (self.w - 2 * n).max(1),
            (self.h - 2 * n).max(1),
        )
    }
}

/// Request sent by `aerolith-wm msg`, one JSON object per line on the IPC socket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "kebab-case")]
pub enum Request {
    /// Run an action, exactly as a key binding would.
    Action {
        action: Action,
    },
    Version,
    Outputs,
    Workspaces,
    Windows,
    /// Counters for performance tests.
    Stats,
    /// Keep the connection open and receive one `Event` per line.
    Subscribe,
    /// Write a PNG of one output (default: the focused one).
    Capture {
        output: Option<String>,
        path: std::path::PathBuf,
    },
    /// Synthetic input for tests; only the headless backend accepts it.
    Input {
        input: TestInput,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestInput {
    /// Evdev key code.
    Key { code: u32, pressed: bool },
    /// Global logical position.
    Motion { x: f64, y: f64 },
    /// Evdev button code.
    Button { code: u32, pressed: bool },
    /// Wheel notches, positive is down.
    Wheel { notches: i32 },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "kebab-case")]
pub enum Response {
    Ok,
    Error { message: String },
    Version { version: String },
    Outputs { outputs: Vec<OutputInfo> },
    Workspaces { workspaces: Vec<WorkspaceInfo> },
    Windows { windows: Vec<WindowInfo> },
    Stats { stats: Stats },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    Workspaces { workspaces: Vec<WorkspaceInfo> },
    Windows { windows: Vec<WindowInfo> },
    Outputs { outputs: Vec<OutputInfo> },
    ConfigReloaded { errors: Vec<String> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    pub description: String,
    pub rect: Rect,
    pub scale: f64,
    /// `3840x2160@143.999`
    pub mode: String,
    pub modes: Vec<String>,
    pub vrr: bool,
    pub focused: bool,
    /// A fullscreen window covers this output; the shell holds no buffers for it.
    pub fullscreen: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceInfo {
    pub id: WorkspaceId,
    /// Name from the config, or the number.
    pub name: String,
    pub output: String,
    pub windows: usize,
    /// Shown on its output right now.
    pub visible: bool,
    pub focused: bool,
    pub urgent: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: WindowId,
    pub title: String,
    pub app_id: String,
    /// `None` while the window is parked in the hatch.
    pub workspace: Option<WorkspaceId>,
    pub rect: Rect,
    pub focused: bool,
    pub floating: bool,
    pub fullscreen: bool,
    pub pid: Option<i32>,
}

/// Monotonic counters since start.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Event-loop iterations: the wakeup count of the main thread.
    pub loop_wakeups: u64,
    pub frames_rendered: u64,
    /// Frames where a client buffer went to the display without composition.
    pub frames_scanned_out: u64,
    /// Frames that were drawn for one refresh and shown a later one.
    pub frames_late: u64,
    /// How long before the display takes it a frame is drawn, in microseconds.
    /// The output with the longest lead; 0 if frames are drawn at once.
    pub frame_lead_us: u32,
    /// Redraws that turned out to have no damage.
    pub frames_empty: u64,
    pub shell_paints: u64,
    /// Bytes of shell buffers alive now.
    pub shell_buffer_bytes: u64,
}
