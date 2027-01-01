//! AEROLITH's own surfaces, drawn on the CPU. No Wayland, no GL.
//!
//! * [`Ui`] lives on the main thread. It holds the [`Model`] and the state of
//!   the open panel, takes keys and pointer events, and returns `Action`s.
//! * [`Painter`] lives on the painter thread. It turns a [`Job`] into pixels.

use aerolith_config::Config;
use aerolith_types::*;
use std::sync::Arc;

mod actions;
mod calc;
mod canvas;
mod draw;
mod fuzzy;
mod launcher;
mod launches;
mod media;
mod metrics;
mod painter;
mod rows;
mod text;
mod theme;
mod ui;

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
    Volume {
        percent: u32,
        muted: bool,
    },
    Microphone {
        muted: bool,
    },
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
pub struct PanelView {
    pub(crate) panel: Panel,
    pub(crate) rows: Arc<Vec<rows::Row>>,
    /// Selected row and cell, and the first row shown.
    pub(crate) sel: usize,
    pub(crate) sub: usize,
    pub(crate) first: usize,
    pub(crate) hover: Option<u32>,
    pub(crate) query: String,
    pub(crate) confirm: Option<usize>,
    pub(crate) by_memory: bool,
    /// Overview: workspace, window, and whether a move waits for its digit.
    pub(crate) ws: WorkspaceId,
    pub(crate) win: Option<WindowId>,
    pub(crate) moving: bool,
    pub(crate) seen: Option<Box<Model>>,
    /// Past readings, for the system monitor.
    pub(crate) history: Arc<Vec<ui::Sample>>,
}

impl PanelView {
    pub(crate) fn new(panel: Panel) -> Self {
        Self {
            panel,
            rows: Arc::default(),
            sel: 0,
            sub: 0,
            first: 0,
            hover: None,
            query: String::new(),
            confirm: None,
            by_memory: false,
            ws: 1,
            win: None,
            moving: false,
            seen: None,
            history: Arc::default(),
        }
    }
}

pub struct Painted {
    /// Physical size.
    pub width: u32,
    pub height: u32,
    pub opaque: bool,
    /// The tiles cover everything and the previous picture is void. Otherwise
    /// they are what changed since that picture of this surface and output.
    pub whole: bool,
    /// They do not overlap.
    pub tiles: Vec<Tile>,
    /// Logical rectangles relative to the surface; later ones are on top.
    pub hits: Vec<Hit>,
}

/// A finished part of a picture.
pub struct Tile {
    /// In physical pixels of the picture.
    pub rect: Rect,
    /// Premultiplied BGRA (DRM `ARGB8888`, little endian). There is a margin
    /// around the tile that is not part of it.
    pub pixels: Vec<u8>,
    /// Pixels per row, and where the tile starts.
    pub stride: i32,
    pub skip: (i32, i32),
}

impl Tile {
    /// The rows of the tile, without the margin.
    pub fn rows(&self) -> impl Iterator<Item = &[u8]> {
        let (from, len) = (self.skip.0 as usize * 4, self.rect.w as usize * 4);
        self.pixels
            .chunks_exact(self.stride as usize * 4)
            .skip(self.skip.1 as usize)
            .take(self.rect.h as usize)
            .map(move |row| &row[from..from + len])
    }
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
    state: ui::State,
}

impl Ui {
    /// `state_dir`: where launch counts are kept (written on a thread, never read again).
    pub fn new(model: Model, state_dir: Option<std::path::PathBuf>) -> Self {
        let mut ui = Self {
            model,
            state: ui::State {
                launches: launches::Launches::load(state_dir),
                panel: None,
                history: Arc::default(),
                sampled: None,
            },
        };
        ui.record();
        ui.order_apps();
        ui
    }
    pub fn panel(&self) -> Option<Panel> {
        self.state.panel.as_ref().map(|v| v.panel)
    }
    pub fn open(&mut self, panel: Panel) {
        self.open_panel(panel);
    }
    pub fn close(&mut self) {
        self.state.panel = None;
    }
    pub fn view(&self) -> Option<PanelView> {
        self.state.panel.clone()
    }
    pub fn key(&mut self, key: Key) -> Outcome {
        self.handle_key(key)
    }
    /// `x`, `y`: position inside the hit rectangle from 0.0 to 1.0.
    pub fn click(&mut self, id: u32, x: f64, _y: f64) -> Outcome {
        self.handle_click(id, x)
    }
    /// The pointer is over this target in the panel now.
    pub fn hover(&mut self, id: Option<u32>) -> Outcome {
        self.handle_hover(id)
    }
    /// Lines, positive is down.
    pub fn scroll(&mut self, lines: f64) -> Outcome {
        self.handle_scroll(lines)
    }
    /// Counts for "most used"; called for every app that is started.
    pub fn launched(&mut self, app_id: &str) {
        self.state.launches.add(app_id);
        self.order_apps();
    }
    /// The model changed: keep selections valid. True if the open panel shows it.
    pub fn model_changed(&mut self) -> bool {
        self.refresh()
    }
    /// Logical height of the bar, 0 when off.
    pub fn bar_height(&self) -> i32 {
        if self.model.config.bar.enabled {
            self.sizes().bar
        } else {
            0
        }
    }
    /// Rectangle of a surface relative to the output, `None` if it has nothing to show.
    pub fn placement(&self, surface: Surface, output: (i32, i32)) -> Option<Rect> {
        self.surface_rect(surface, output)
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

pub fn colors(config: &Config, oled: bool) -> Colors {
    let p = theme::Palette::new(config, oled);
    let mut backdrop = p.bg.to_f32();
    backdrop[3] = 0.64;
    Colors {
        background: p.bg.to_f32(),
        border: p.grid.to_f32(),
        border_focused: p.signal.to_f32(),
        border_urgent: p.critical.to_f32(),
        backdrop,
    }
}

pub use painter::Painter;

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}
