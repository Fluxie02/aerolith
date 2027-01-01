//! Where every window goes. Pure state and arithmetic: no Wayland, no clock.
//! The compositor calls the methods below, then `arrange()` and applies it.
//!
//! Model: numbered workspaces are shared by all outputs. Each output shows
//! exactly one workspace and each workspace belongs to one output (the output
//! it was last shown on). Asking for a workspace that is visible elsewhere
//! moves focus there; it never swaps displays. A workspace that is empty and
//! not visible does not exist in `workspaces()`, except `1..=persistent`.

mod arrange;
mod focus;
mod geom;
mod outputs;
mod state;
mod tree;
mod windows;
mod workspaces;

use aerolith_types::{Rect, WindowId, WorkspaceId};
pub use state::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutKind {
    /// Each new window halves the focused one, along its longer side.
    #[default]
    Dwindle,
    /// One main window on the left, the others stacked on the right.
    Master,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub kind: LayoutKind,
    /// Between tiled windows, logical pixels.
    pub inner_gap: i32,
    /// Between windows and the edge of the usable area.
    pub outer_gap: i32,
    /// A single tiled window gets no gaps and no border.
    pub smart_gaps: bool,
    /// Workspaces that always exist.
    pub persistent: u32,
    /// Workspace to output name; used when that output is present.
    pub pinned: Vec<(WorkspaceId, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenKind {
    /// The whole output, above the bar.
    Full,
    /// The usable area without gaps.
    Maximized,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Insert {
    /// Default: the focused workspace.
    pub workspace: Option<WorkspaceId>,
    pub floating: bool,
    /// Wanted size when floating; centred, clamped to the usable area.
    pub size: Option<(i32, i32)>,
    /// Centre over this window (dialogs), and use its workspace.
    pub parent: Option<WindowId>,
    pub fullscreen: Option<FullscreenKind>,
    /// Do not take the focus.
    pub no_focus: bool,
    /// Put it straight into the hatch.
    pub parked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub id: WindowId,
    /// Global logical rectangle of the window without its border.
    pub rect: Rect,
    pub floating: bool,
    pub fullscreen: Option<FullscreenKind>,
    pub focused: bool,
    /// Shown inside the open hatch.
    pub hatch: bool,
    /// Draw a border (off for fullscreen and for a single window with smart gaps).
    pub border: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutputArrangement {
    pub output: String,
    pub workspace: WorkspaceId,
    /// Visible windows, bottom to top. With a `Full` fullscreen window, only
    /// that window and floating windows that were focused after it.
    pub windows: Vec<Placed>,
    pub fullscreen: Option<WindowId>,
    pub hatch_open: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub output: String,
    pub windows: Vec<WindowId>,
    pub visible: bool,
    pub focused: bool,
}
