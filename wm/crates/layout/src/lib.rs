//! Where every window goes. Pure state and arithmetic: no Wayland, no clock.
//! The compositor calls the methods below, then `arrange()` and applies it.
//!
//! Model: numbered workspaces are shared by all outputs. Each output shows
//! exactly one workspace and each workspace belongs to one output (the output
//! it was last shown on). Asking for a workspace that is visible elsewhere
//! moves focus there; it never swaps displays. A workspace that is empty and
//! not visible does not exist in `workspaces()`, except `1..=persistent`.

use aerolith_types::{Direction, Rect, WindowId, WorkspaceId};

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

pub struct Layout {
    _p: (),
}

#[allow(unused_variables)]
impl Layout {
    pub fn new(options: Options) -> Self {
        todo!()
    }
    pub fn set_options(&mut self, options: Options) {
        todo!()
    }

    /// `area` is the whole output, `usable` what bars leave free. The first
    /// output gets workspace 1; later ones the lowest workspace not visible,
    /// or the ones that were on it before it was unplugged.
    pub fn add_output(&mut self, name: &str, area: Rect, usable: Rect) {
        todo!()
    }
    pub fn set_output_area(&mut self, name: &str, area: Rect, usable: Rect) {
        todo!()
    }
    /// Its workspaces move to another output and return when it comes back.
    /// Without any output, windows are kept and nothing is visible.
    pub fn remove_output(&mut self, name: &str) {
        todo!()
    }
    pub fn focused_output(&self) -> Option<&str> {
        todo!()
    }
    /// Also moves window focus to that output's workspace.
    pub fn focus_output(&mut self, name: &str) {
        todo!()
    }
    pub fn output_in_direction(&self, dir: Direction) -> Option<String> {
        todo!()
    }

    pub fn insert(&mut self, id: WindowId, insert: Insert) {
        todo!()
    }
    /// Focus goes to the window used before it on that workspace.
    pub fn remove(&mut self, id: WindowId) {
        todo!()
    }
    pub fn contains(&self, id: WindowId) -> bool {
        todo!()
    }

    pub fn focused(&self) -> Option<WindowId> {
        todo!()
    }
    /// Shows its workspace, or opens the hatch, if needed.
    pub fn focus(&mut self, id: WindowId) {
        todo!()
    }
    /// Nearest window in that direction by geometry, crossing outputs.
    pub fn focus_direction(&mut self, dir: Direction) {
        todo!()
    }
    /// `forward` in layout order, wrapping around.
    pub fn focus_step(&mut self, forward: bool) {
        todo!()
    }
    pub fn focus_last(&mut self) {
        todo!()
    }

    /// Tiled: swap with the neighbour, or go to the next output at the edge.
    /// Floating: move by 5 % of the output.
    pub fn move_direction(&mut self, dir: Direction) {
        todo!()
    }
    /// Grow by percent of the output; negative shrinks.
    pub fn resize_focused(&mut self, width: i32, height: i32) {
        todo!()
    }
    /// Pointer resize by logical pixels. `left`/`top`: the edge being dragged.
    /// Tiled windows move the split next to that edge.
    pub fn resize_by(&mut self, id: WindowId, dx: i32, dy: i32, left: bool, top: bool) {
        todo!()
    }
    /// Only for floating windows; may cross to another output's workspace,
    /// decided by the centre of the rectangle.
    pub fn set_floating_rect(&mut self, id: WindowId, rect: Rect) {
        todo!()
    }
    /// Drop a dragged tiled window at a point: swap with the tile below it.
    pub fn drop_at(&mut self, id: WindowId, x: f64, y: f64) {
        todo!()
    }
    pub fn toggle_floating(&mut self, id: WindowId) {
        todo!()
    }
    pub fn set_fullscreen(&mut self, id: WindowId, kind: Option<FullscreenKind>) {
        todo!()
    }
    pub fn fullscreen(&self, id: WindowId) -> Option<FullscreenKind> {
        todo!()
    }
    pub fn toggle_split(&mut self) {
        todo!()
    }
    pub fn cycle_layout(&mut self) {
        todo!()
    }

    pub fn show_workspace(&mut self, id: WorkspaceId) {
        todo!()
    }
    /// Next or previous existing workspace on the focused output; past the
    /// last one a new empty one, unless the current one is empty.
    pub fn show_workspace_step(&mut self, forward: bool) {
        todo!()
    }
    pub fn show_last_workspace(&mut self) {
        todo!()
    }
    pub fn move_to_workspace(&mut self, id: WindowId, workspace: WorkspaceId, follow: bool) {
        todo!()
    }
    pub fn move_to_output(&mut self, id: WindowId, dir: Direction) {
        todo!()
    }
    /// `None` while parked in the hatch or unknown.
    pub fn workspace_of(&self, id: WindowId) -> Option<WorkspaceId> {
        todo!()
    }

    /// The hatch opens over the focused output, with its windows tiled in a
    /// centred area of 80 % of the usable area. Opening focuses its last used
    /// window, closing returns focus.
    pub fn toggle_hatch(&mut self) {
        todo!()
    }
    pub fn hatch_open(&self) -> bool {
        todo!()
    }
    pub fn parked(&self) -> Vec<WindowId> {
        todo!()
    }
    /// Into the hatch, or out of it onto the focused workspace.
    pub fn toggle_parked(&mut self, id: WindowId) {
        todo!()
    }

    pub fn workspaces(&self) -> Vec<Workspace> {
        todo!()
    }
    pub fn arrange(&self) -> Vec<OutputArrangement> {
        todo!()
    }
    /// The rectangle a window has, or would have if its workspace were shown.
    pub fn rect_of(&self, id: WindowId) -> Option<Rect> {
        todo!()
    }
}
