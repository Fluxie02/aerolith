//! The state and the housekeeping that keeps it consistent.
//!
//! Focus is not stored: it is the newest entry of the history of the space in
//! front (the open hatch on the focused output, else its workspace). Every
//! mutating method ends in `sync`, which restores the other invariants.

use std::collections::{BTreeMap, HashMap};

use aerolith_types::{Rect, WindowId, WorkspaceId};

use crate::geom;
use crate::tree::Node;
use crate::{FullscreenKind, LayoutKind, Options};

/// Where a window lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Loc {
    Ws(WorkspaceId),
    Hatch,
}

/// The windows of a workspace or of the hatch.
#[derive(Debug, Clone)]
pub(crate) struct Space {
    pub tree: Option<Node>,
    /// In the order they started floating here.
    pub floating: Vec<WindowId>,
    /// Every window of the space, most recently used last.
    pub history: Vec<WindowId>,
    /// Layout chosen with `cycle_layout`.
    pub kind: Option<LayoutKind>,
    pub master_ratio: f64,
}

impl Default for Space {
    fn default() -> Self {
        Self {
            tree: None,
            floating: Vec::new(),
            history: Vec::new(),
            kind: None,
            master_ratio: 0.5,
        }
    }
}

impl Space {
    /// The tiled windows in layout order, then the floating ones.
    pub fn ordered(&self) -> Vec<WindowId> {
        let mut out = self.tiled();
        out.extend(&self.floating);
        out
    }

    pub fn tiled(&self) -> Vec<WindowId> {
        let mut out = Vec::new();
        if let Some(t) = &self.tree {
            t.leaves(&mut |id| out.push(id));
        }
        out
    }

    /// Takes a window out of the tree.
    pub fn untile(&mut self, id: WindowId) {
        self.tree = self.tree.take().and_then(|t| t.without(id));
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Ws {
    pub space: Space,
    /// The present output it belongs to.
    pub output: Option<String>,
    /// An unplugged output it returns to.
    pub home: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Window {
    pub loc: Loc,
    pub floating: bool,
    /// Floating rectangle and the usable area it was placed in.
    pub float: Option<(Rect, Rect)>,
    pub size: Option<(i32, i32)>,
    pub parent: Option<WindowId>,
    pub fullscreen: Option<FullscreenKind>,
    /// Stacking order among floating windows.
    pub raised: u64,
    /// When it last had the focus; 0 if never.
    pub used: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct Output {
    pub name: String,
    pub area: Rect,
    pub usable: Rect,
    pub active: WorkspaceId,
}

/// The whole window arrangement.
pub struct Layout {
    pub(crate) options: Options,
    pub(crate) outputs: Vec<Output>,
    pub(crate) focused_output: Option<String>,
    /// The focused workspace, remembered while there is no output.
    pub(crate) current: WorkspaceId,
    pub(crate) workspaces: BTreeMap<WorkspaceId, Ws>,
    pub(crate) hatch: Space,
    /// Output the hatch is open on.
    pub(crate) hatch_on: Option<String>,
    pub(crate) windows: HashMap<WindowId, Window>,
    /// Focus history over everything, newest last.
    pub(crate) history: Vec<WindowId>,
    /// Workspace shown by each unplugged output.
    pub(crate) unplugged: HashMap<String, WorkspaceId>,
    pub(crate) seen_ws: WorkspaceId,
    pub(crate) last_ws: Option<WorkspaceId>,
    seen_focus: Option<WindowId>,
    clock: u64,
}

impl Layout {
    pub fn new(options: Options) -> Self {
        Self {
            options,
            outputs: Vec::new(),
            focused_output: None,
            current: 1,
            workspaces: BTreeMap::new(),
            hatch: Space::default(),
            hatch_on: None,
            windows: HashMap::new(),
            history: Vec::new(),
            unplugged: HashMap::new(),
            seen_ws: 1,
            last_ws: None,
            seen_focus: None,
            clock: 0,
        }
    }

    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.apply_pins();
        self.sync();
    }

    pub(crate) fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    pub(crate) fn output(&self, name: &str) -> Option<&Output> {
        self.outputs.iter().find(|o| o.name == name)
    }

    pub(crate) fn front_output(&self) -> Option<&Output> {
        self.focused_output.as_deref().and_then(|n| self.output(n))
    }

    pub(crate) fn output_mut(&mut self, name: &str) -> Option<&mut Output> {
        self.outputs.iter_mut().find(|o| o.name == name)
    }

    pub(crate) fn current_ws(&self) -> WorkspaceId {
        self.front_output().map_or(self.current, |o| o.active)
    }

    pub(crate) fn output_showing(&self, ws: WorkspaceId) -> Option<&Output> {
        self.outputs.iter().find(|o| o.active == ws)
    }

    pub(crate) fn space(&self, loc: Loc) -> Option<&Space> {
        match loc {
            Loc::Ws(id) => self.workspaces.get(&id).map(|w| &w.space),
            Loc::Hatch => Some(&self.hatch),
        }
    }

    pub(crate) fn space_mut(&mut self, loc: Loc) -> &mut Space {
        match loc {
            Loc::Ws(id) => &mut self.ws_mut(id).space,
            Loc::Hatch => &mut self.hatch,
        }
    }

    /// The workspace, created on its pinned or the focused output if new.
    pub(crate) fn ws_mut(&mut self, id: WorkspaceId) -> &mut Ws {
        if !self.workspaces.contains_key(&id) {
            let output = self.output_for(id).map(str::to_string);
            self.workspaces.insert(
                id,
                Ws {
                    output,
                    ..Ws::default()
                },
            );
        }
        self.workspaces.entry(id).or_default()
    }

    pub(crate) fn pinned_to(&self, id: WorkspaceId) -> Option<&str> {
        self.options
            .pinned
            .iter()
            .find(|(w, n)| *w == id && self.output(n).is_some())
            .map(|(_, n)| n.as_str())
    }

    /// The output showing a workspace, else the one it belongs to.
    pub(crate) fn output_of(&self, id: WorkspaceId) -> Option<&str> {
        self.output_showing(id)
            .map(|o| o.name.as_str())
            .or_else(|| self.workspaces.get(&id)?.output.as_deref())
    }

    /// As `output_of`; for a workspace that has none yet, where it would go.
    pub(crate) fn output_for(&self, id: WorkspaceId) -> Option<&str> {
        self.output_of(id)
            .or_else(|| self.pinned_to(id))
            .or(self.focused_output.as_deref())
    }

    /// The space the keyboard is in.
    pub(crate) fn front(&self) -> Loc {
        let hatch_here = self.hatch_on.is_some() && self.hatch_on == self.focused_output;
        if hatch_here && !self.hatch.history.is_empty() {
            Loc::Hatch
        } else {
            Loc::Ws(self.current_ws())
        }
    }

    pub(crate) fn fullscreen_in(&self, loc: Loc) -> Option<WindowId> {
        let space = self.space(loc)?;
        space
            .history
            .iter()
            .copied()
            .find(|id| self.windows.get(id).is_some_and(|w| w.fullscreen.is_some()))
    }

    /// Whether a floating window shows over the fullscreen window `full`.
    pub(crate) fn above(&self, id: WindowId, full: WindowId) -> bool {
        let (Some(w), Some(f)) = (self.windows.get(&id), self.windows.get(&full)) else {
            return false;
        };
        if !w.floating {
            return false;
        }
        if w.used > f.used {
            return true;
        }
        let mut parent = w.parent;
        // Bounded: a client may declare a cycle.
        for _ in 0..16 {
            match parent {
                Some(p) if p == full => return true,
                Some(p) => parent = self.windows.get(&p).and_then(|w| w.parent),
                None => break,
            }
        }
        false
    }

    /// Area a space is laid out in: (output, usable). Without any output
    /// there is none.
    pub(crate) fn areas(&self, loc: Loc) -> Option<(Rect, Rect)> {
        let name = match loc {
            Loc::Ws(id) => self.output_of(id),
            Loc::Hatch => self.hatch_on.as_deref(),
        };
        let output = name
            .and_then(|n| self.output(n))
            .or_else(|| self.front_output())?;
        let u = output.usable;
        let usable = match loc {
            Loc::Ws(_) => u,
            Loc::Hatch => {
                let w = (u.w * 4 / 5).max(1);
                let h = (u.h * 4 / 5).max(1);
                Rect::new(u.x + (u.w - w) / 2, u.y + (u.h - h) / 2, w, h)
            }
        };
        Some((output.area, usable))
    }

    /// Gives floating windows without a position one, once there is a screen.
    fn place_floating(&mut self) {
        let mut waiting: Vec<WindowId> = self
            .windows
            .iter()
            .filter(|(_, w)| w.floating && w.float.is_none())
            .map(|(id, _)| *id)
            .collect();
        // Parents are older than their dialogs.
        waiting.sort_unstable();
        for id in waiting {
            let Some(w) = self.windows.get(&id) else {
                continue;
            };
            let (loc, size, parent) = (w.loc, w.size, w.parent);
            let Some((_, usable)) = self.areas(loc) else {
                continue;
            };
            let over = parent
                .filter(|p| self.windows.get(p).is_some_and(|p| p.loc == loc))
                .and_then(|p| self.base_rect(p))
                .unwrap_or(usable);
            let size = size.unwrap_or((usable.w * 3 / 5, usable.h * 3 / 5));
            let rect = geom::centred(size, over, usable);
            if let Some(w) = self.windows.get_mut(&id) {
                w.float = Some((rect, usable));
            }
        }
    }

    /// Puts `id` at the new end of its space's history and on top.
    pub(crate) fn touch(&mut self, id: WindowId) {
        let now = self.tick();
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        w.used = now;
        w.raised = now;
        let loc = w.loc;
        move_to_end(&mut self.space_mut(loc).history, id);
    }

    /// Ends the fullscreen of whichever other window has it in a space.
    pub(crate) fn end_fullscreen(&mut self, loc: Loc, keep: WindowId) {
        if let Some(full) = self.fullscreen_in(loc)
            && full != keep
            && let Some(w) = self.windows.get_mut(&full)
        {
            w.fullscreen = None;
        }
    }

    /// A window that hides the rest must be the focused one, unless what is
    /// used instead shows above it.
    fn settle(&mut self) {
        // Usually none, and then nothing is allocated.
        let hidden: Vec<WindowId> = self
            .workspaces
            .keys()
            .map(|id| Loc::Ws(*id))
            .chain([Loc::Hatch])
            .filter_map(|loc| {
                let top = *self.space(loc)?.history.last()?;
                let full = self.fullscreen_in(loc)?;
                (full != top && !self.above(top, full)).then_some(full)
            })
            .collect();
        for full in hidden {
            self.touch(full);
        }
    }

    pub(crate) fn sync(&mut self) {
        for i in 0..self.outputs.len() {
            let id = self.outputs[i].active;
            if self.workspaces.get(&id).and_then(|w| w.output.as_ref())
                != Some(&self.outputs[i].name)
            {
                let name = self.outputs[i].name.clone();
                self.ws_mut(id).output = Some(name);
            }
        }
        self.current = self.current_ws();
        let persistent = self.options.persistent;
        let (current, outputs) = (self.current, &self.outputs);
        self.workspaces.retain(|id, w| {
            !w.space.history.is_empty()
                || *id <= persistent
                || *id == current
                || outputs.iter().any(|o| o.active == *id)
                || w.space.kind.is_some()
        });
        self.settle();
        self.place_floating();
        if self.current != self.seen_ws {
            self.last_ws = Some(self.seen_ws);
            self.seen_ws = self.current;
        }
        let focused = self.focused();
        if focused != self.seen_focus {
            if let Some(id) = focused {
                self.touch(id);
                move_to_end(&mut self.history, id);
            }
            self.seen_focus = focused;
        }
    }
}

/// Makes `id` the newest entry of a history.
pub(crate) fn move_to_end(history: &mut Vec<WindowId>, id: WindowId) {
    history.retain(|h| *h != id);
    history.push(id);
}
