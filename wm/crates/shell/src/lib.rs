//! AEROLITH's own surfaces, drawn on the CPU. No Wayland, no GL.
//!
//! * [`Ui`] lives on the main thread. It holds the [`Model`] and the state of
//!   the open panel, takes keys and pointer events, and returns `Action`s.
//! * [`Painter`] lives on the painter thread. It turns a [`Job`] into pixels.

use aerolith_config::Config;
use aerolith_types::*;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Surface {
    /// The desktop behind all windows. Opaque, whole output.
    Ground,
    /// Opaque, full width, `Ui::bar_height` high.
    Bar,
    /// The open panel. Its own rectangle, see `Ui::placement`.
    Panel,
    /// Notification column.
    Notices,
    /// Volume, brightness and similar feedback.
    Osd,
    /// Lock screen. Opaque, whole output.
    Lock,
}

/// Everything the shell can show. Cheap to clone: big parts are shared.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub config: Arc<Config>,
    pub config_errors: Arc<Vec<String>>,
    /// Local time, set by the compositor.
    pub time: LocalTime,
    pub outputs: Arc<Vec<OutputInfo>>,
    pub workspaces: Arc<Vec<WorkspaceInfo>>,
    pub windows: Arc<Vec<WindowInfo>>,
    pub hatch_open: bool,
    pub audio: Option<Audio>,
    pub battery: Option<Battery>,
    pub network: Option<Network>,
    pub bluetooth: Option<Bluetooth>,
    pub media: Option<Media>,
    pub brightness: Option<u32>,
    pub telemetry: Option<Arc<Telemetry>>,
    pub apps: Arc<Vec<App>>,
    /// Newest first; what the notice column shows.
    pub notices: Vec<Notification>,
    /// Newest first.
    pub history: Arc<Vec<Notification>>,
    pub do_not_disturb: bool,
    /// Something captures the screen: a privacy sign in the bar.
    pub screen_shared: bool,
    pub osd: Option<Osd>,
    pub lock: LockModel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LocalTime {
    pub year: i32,
    /// 1-12
    pub month: u32,
    pub day: u32,
    /// 0 = Monday
    pub weekday: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Osd {
    Volume { percent: u32, muted: bool },
    Microphone { muted: bool },
    Brightness(u32),
    /// Short feedback: `Screenshot saved`.
    Message(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LockModel {
    /// Characters typed; the password itself never gets here.
    pub typed: usize,
    pub checking: bool,
    /// `Wrong password`, `Try again in 30 s`.
    pub message: Option<String>,
    pub caps_lock: bool,
    pub user: String,
}

/// One surface to draw.
#[derive(Debug, Clone)]
pub struct Job {
    pub surface: Surface,
    pub output: String,
    /// Logical size.
    pub size: (i32, i32),
    pub scale: f64,
    pub oled: bool,
    pub model: Model,
    /// State of the open panel, for `Surface::Panel`.
    pub panel: Option<PanelView>,
}

/// Snapshot of the open panel's state. Contents belong to this crate.
#[derive(Debug, Clone)]
pub struct PanelView {}

pub struct Painted {
    /// Physical size.
    pub width: u32,
    pub height: u32,
    /// Premultiplied BGRA (DRM `ARGB8888`, little endian), `width * 4` stride.
    pub pixels: Vec<u8>,
    pub opaque: bool,
    /// Changed parts since the previous picture of this surface and output, in
    /// physical pixels; `None` means everything.
    pub damage: Option<Vec<Rect>>,
    /// Logical rectangles relative to the surface; later ones are on top.
    pub hits: Vec<Hit>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Action(Action),
    /// Scroll here changes the volume, and so on: (up, down).
    Scroll(Action, Action),
    /// Handled by `Ui::click` (rows, tabs, sliders). Opaque to the compositor.
    Ui(u32),
    /// Takes the pointer but does nothing.
    Block,
}

/// What a key or click in the UI leads to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Outcome {
    pub actions: Vec<Action>,
    /// The panel must be painted again.
    pub repaint: bool,
}

/// Keys the panels care about; text input arrives as `Text`.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    Text(String),
    Enter,
    Escape,
    Backspace,
    /// Ctrl+Backspace, Ctrl+W
    DeleteWord,
    Delete,
    Tab,
    BackTab,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    /// Ctrl + letter
    Ctrl(char),
}

pub struct Ui {
    pub model: Model,
}

#[allow(unused_variables)]
impl Ui {
    /// `state_dir`: where launch counts are kept (written on a thread, never read again).
    pub fn new(model: Model, state_dir: Option<std::path::PathBuf>) -> Self {
        todo!()
    }
    pub fn panel(&self) -> Option<Panel> {
        todo!()
    }
    pub fn open(&mut self, panel: Panel) {
        todo!()
    }
    pub fn close(&mut self) {
        todo!()
    }
    pub fn view(&self) -> Option<PanelView> {
        todo!()
    }
    pub fn key(&mut self, key: Key) -> Outcome {
        todo!()
    }
    /// `x`, `y`: position inside the hit rectangle from 0.0 to 1.0.
    pub fn click(&mut self, id: u32, x: f64, y: f64) -> Outcome {
        todo!()
    }
    /// The pointer is over this target in the panel now.
    pub fn hover(&mut self, id: Option<u32>) -> Outcome {
        todo!()
    }
    /// Lines, positive is down.
    pub fn scroll(&mut self, lines: f64) -> Outcome {
        todo!()
    }
    /// Counts for "most used"; called for every app that is started.
    pub fn launched(&mut self, app_id: &str) {
        todo!()
    }
    /// The model changed: keep selections valid. True if the open panel shows it.
    pub fn model_changed(&mut self) -> bool {
        todo!()
    }
    /// Logical height of the bar, 0 when off.
    pub fn bar_height(&self) -> i32 {
        todo!()
    }
    /// Rectangle of a surface relative to the output, `None` if it has nothing to show.
    pub fn placement(&self, surface: Surface, output: (i32, i32)) -> Option<Rect> {
        todo!()
    }
}

/// Colours the compositor needs itself, as linear-free sRGB 0.0-1.0 RGBA.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub background: [f32; 4],
    pub border: [f32; 4],
    pub border_focused: [f32; 4],
    pub border_urgent: [f32; 4],
    /// Dims windows behind the hatch and panels.
    pub backdrop: [f32; 4],
}

#[allow(unused_variables)]
pub fn colors(config: &Config, oled: bool) -> Colors {
    todo!()
}

pub struct Painter {
    _p: (),
}

#[allow(unused_variables)]
impl Painter {
    /// Loads fonts; slow, call it on the painter thread.
    pub fn new() -> Self {
        todo!()
    }
    pub fn paint(&mut self, job: &Job) -> Painted {
        todo!()
    }
    /// Drop caches kept for this output and surface.
    pub fn forget(&mut self, surface: Surface, output: &str) {
        todo!()
    }
}
impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}
