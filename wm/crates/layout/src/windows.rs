//! Adding, removing, floating, fullscreen, resizing and dragging windows.

use aerolith_types::{Direction, Rect, WindowId, WorkspaceId};

use crate::geom;
use crate::state::{Layout, Loc, Window};
use crate::tree::{MAX_RATIO, MIN_RATIO, Node};
use crate::{FullscreenKind, Insert, LayoutKind};

impl Layout {
    pub fn insert(&mut self, id: WindowId, insert: Insert) {
        if self.windows.contains_key(&id) {
            return;
        }
        let parent = insert.parent.filter(|p| self.windows.contains_key(p));
        let parent_loc = parent.and_then(|p| self.windows.get(&p)).map(|w| w.loc);
        let explicit = insert.workspace.filter(|w| *w > 0);
        let loc = if insert.parked {
            Loc::Hatch
        } else if let Some(loc) = parent_loc {
            loc
        } else if let Some(ws) = explicit {
            Loc::Ws(ws)
        } else if self.hatch_on.is_some() && self.hatch_on == self.focused_output {
            Loc::Hatch
        } else {
            Loc::Ws(self.current_ws())
        };
        let hidden =
            !insert.floating && insert.fullscreen.is_none() && self.fullscreen_in(loc).is_some();
        let takes_focus = !insert.no_focus && !hidden;

        let raised = self.tick();
        self.windows.insert(
            id,
            Window {
                loc,
                floating: insert.floating,
                float: None,
                size: insert.size,
                parent,
                fullscreen: None,
                raised,
                used: 0,
            },
        );
        self.attach(id, loc);
        if let Some(kind) = insert.fullscreen {
            self.make_fullscreen(id, Some(kind));
        }
        if takes_focus {
            // Only an explicit workspace brings it into view.
            if explicit.is_some() && !insert.parked && parent.is_none() {
                self.reveal(id);
            }
            self.touch(id);
        }
        self.sync();
    }

    /// Focus goes to the window used before it on that workspace.
    pub fn remove(&mut self, id: WindowId) {
        let Some(loc) = self.windows.get(&id).map(|w| w.loc) else {
            return;
        };
        self.detach(id, loc);
        self.windows.remove(&id);
        self.history.retain(|h| *h != id);
        self.close_emptied_hatch(loc);
        self.sync();
    }

    pub fn contains(&self, id: WindowId) -> bool {
        self.windows.contains_key(&id)
    }

    pub(crate) fn close_emptied_hatch(&mut self, left: Loc) {
        if left == Loc::Hatch && self.hatch.history.is_empty() {
            self.hatch_on = None;
        }
    }

    /// Adds a window to a space, as the least recently used one.
    pub(crate) fn attach(&mut self, id: WindowId, loc: Loc) {
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        w.loc = loc;
        if w.floating {
            let space = self.space_mut(loc);
            space.floating.push(id);
            space.history.insert(0, id);
        } else {
            self.tile(id, loc);
            self.space_mut(loc).history.insert(0, id);
        }
    }

    /// Puts a window into the tree of a space.
    fn tile(&mut self, id: WindowId, loc: Loc) {
        let kind = self.kind_of(loc);
        let gap = self.options.inner_gap;
        let area = self
            .areas(loc)
            .map_or(Rect::new(0, 0, 1920, 1080), |(_, u)| u);
        let space = self.space_mut(loc);
        let tiled = space.tiled();
        let recent = space.history.iter().rev().find(|h| tiled.contains(h));
        let target = match kind {
            LayoutKind::Dwindle => recent.or(tiled.last()),
            // The stack grows at the bottom.
            LayoutKind::Master => tiled.last(),
        };
        let Some(&target) = target else {
            space.tree = Some(Node::Leaf(id));
            return;
        };
        if let Some(tree) = &mut space.tree {
            let mut rects = Vec::new();
            tree.rects(area, gap.max(0), &mut rects);
            let horizontal = rects
                .iter()
                .find(|(l, _)| *l == target)
                .is_none_or(|(_, r)| r.w >= r.h);
            tree.split_leaf(target, id, horizontal);
        }
    }

    pub(crate) fn detach(&mut self, id: WindowId, loc: Loc) {
        let space = self.space_mut(loc);
        space.history.retain(|h| *h != id);
        space.floating.retain(|h| *h != id);
        space.tree = space.tree.take().and_then(|t| t.without(id));
    }

    pub fn toggle_floating(&mut self, id: WindowId) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let (loc, floating) = (w.loc, w.floating);
        let tile = self.base_rect(id);
        let areas = self.areas(loc);
        let now = self.tick();
        let Some(w) = self.windows.get_mut(&id) else {
            return;
        };
        w.fullscreen = None;
        w.floating = !floating;
        w.raised = now;
        if floating {
            let space = self.space_mut(loc);
            space.floating.retain(|f| *f != id);
            self.tile(id, loc);
        } else {
            if w.float.is_none()
                && let (Some(t), Some((_, usable))) = (tile, areas)
            {
                let size = w
                    .size
                    .unwrap_or((t.w.min(usable.w * 4 / 5), t.h.min(usable.h * 4 / 5)));
                w.float = Some((geom::centred(size, t, usable), usable));
            }
            let space = self.space_mut(loc);
            space.tree = space.tree.take().and_then(|t| t.without(id));
            space.floating.push(id);
        }
        self.sync();
    }

    /// Sets or clears fullscreen without the housekeeping.
    pub(crate) fn make_fullscreen(&mut self, id: WindowId, kind: Option<FullscreenKind>) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let (loc, old) = (w.loc, w.fullscreen);
        if kind.is_some() && old.is_none() {
            if let Some(other) = self.fullscreen_in(loc)
                && let Some(o) = self.windows.get_mut(&other)
            {
                o.fullscreen = None;
            }
            self.touch(id);
        }
        if let Some(w) = self.windows.get_mut(&id) {
            w.fullscreen = kind;
        }
    }

    pub fn set_fullscreen(&mut self, id: WindowId, kind: Option<FullscreenKind>) {
        self.make_fullscreen(id, kind);
        self.sync();
    }

    pub fn fullscreen(&self, id: WindowId) -> Option<FullscreenKind> {
        self.windows.get(&id).and_then(|w| w.fullscreen)
    }

    pub fn toggle_split(&mut self) {
        let Some(id) = self.focused() else { return };
        let loc = self.front();
        if let Some(tree) = &mut self.space_mut(loc).tree {
            tree.toggle_split(id);
        }
        self.sync();
    }

    pub(crate) fn kind_of(&self, loc: Loc) -> LayoutKind {
        self.space(loc)
            .and_then(|s| s.kind)
            .unwrap_or(self.options.kind)
    }

    pub fn cycle_layout(&mut self) {
        let loc = self.front();
        let next = match self.kind_of(loc) {
            LayoutKind::Dwindle => LayoutKind::Master,
            LayoutKind::Master => LayoutKind::Dwindle,
        };
        self.space_mut(loc).kind = Some(next);
        self.sync();
    }

    /// Stores a floating rectangle for a window, moving it to the output under
    /// its centre.
    fn place_at(&mut self, id: WindowId, rect: Rect) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let mut loc = w.loc;
        if let Loc::Ws(ws) = loc {
            let (cx, cy) = rect.center();
            let under = self
                .outputs
                .iter()
                .find(|o| o.area.contains(f64::from(cx), f64::from(cy)));
            let here = self
                .output_showing(ws)
                .map(|o| o.area.contains(f64::from(cx), f64::from(cy)));
            if let Some(o) = under
                && here == Some(false)
            {
                let target = o.active;
                let follow = self.focused() == Some(id);
                self.transfer_to(id, Loc::Ws(target), follow);
                loc = Loc::Ws(target);
            }
        }
        let Some((_, usable)) = self.areas(loc) else {
            return;
        };
        if let Some(w) = self.windows.get_mut(&id) {
            w.float = Some((geom::reachable(rect, usable), usable));
        }
    }

    /// Only for floating windows; may cross to another output's workspace,
    /// decided by the centre of the rectangle.
    pub fn set_floating_rect(&mut self, id: WindowId, rect: Rect) {
        if self
            .windows
            .get(&id)
            .is_some_and(|w| w.floating && w.fullscreen.is_none())
        {
            // Client values: keep the arithmetic far from overflow.
            const LIMIT: i32 = 1 << 24;
            let rect = Rect::new(
                rect.x.clamp(-LIMIT, LIMIT),
                rect.y.clamp(-LIMIT, LIMIT),
                rect.w.clamp(1, LIMIT),
                rect.h.clamp(1, LIMIT),
            );
            self.place_at(id, rect);
            self.sync();
        }
    }

    /// Floating: move by 5 % of the output. Tiled: swap with the neighbour,
    /// or go to the next output at the edge.
    pub fn move_direction(&mut self, dir: Direction) {
        let Some(id) = self.focused() else { return };
        let loc = self.front();
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        if w.floating {
            let (Some(mut r), Some((area, _))) = (self.base_rect(id), self.areas(loc)) else {
                return;
            };
            if w.fullscreen.is_some() {
                return;
            }
            match dir {
                Direction::Left => r.x -= area.w / 20,
                Direction::Right => r.x += area.w / 20,
                Direction::Up => r.y -= area.h / 20,
                Direction::Down => r.y += area.h / 20,
            }
            self.place_at(id, r);
            self.sync();
            return;
        }
        let tiled = self.space(loc).map(|s| s.tiled()).unwrap_or_default();
        match self.neighbour(id, dir, tiled.iter().map(|t| (*t, false))) {
            Some(other) => {
                if let Some(tree) = &mut self.space_mut(loc).tree {
                    tree.swap(id, other);
                }
                self.sync();
            }
            None => self.move_to_output(id, dir),
        }
    }

    /// Grow by percent of the output; negative shrinks.
    pub fn resize_focused(&mut self, width: i32, height: i32) {
        let Some(id) = self.focused() else { return };
        let loc = self.front();
        let Some((area, _)) = self.areas(loc) else {
            return;
        };
        let px = |percent: i32, len: i32| {
            (i64::from(percent.clamp(-100, 100)) * i64::from(len) / 100) as i32
        };
        let (dw, dh) = (px(width, area.w), px(height, area.h));
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        if w.fullscreen.is_some() {
            return;
        }
        if w.floating {
            if let Some(mut r) = self.base_rect(id) {
                r.w = (r.w + dw).clamp(REACH_MIN, area.w.max(REACH_MIN));
                r.h = (r.h + dh).clamp(REACH_MIN, area.h.max(REACH_MIN));
                self.place_at(id, r);
            }
        } else {
            match self.kind_of(loc) {
                LayoutKind::Dwindle => {
                    self.resize_tree(id, loc, true, None, dw);
                    self.resize_tree(id, loc, false, None, dh);
                }
                LayoutKind::Master => {
                    let space = self.space_mut(loc);
                    let master = space.tiled().first() == Some(&id);
                    let change = f64::from(width.clamp(-100, 100)) / 100.0;
                    let change = if master { change } else { -change };
                    space.master_ratio = (space.master_ratio + change).clamp(MIN_RATIO, MAX_RATIO);
                }
            }
        }
        self.sync();
    }

    /// False if the window has no split on that side.
    fn resize_tree(
        &mut self,
        id: WindowId,
        loc: Loc,
        horizontal: bool,
        side: Option<bool>,
        delta: i32,
    ) -> bool {
        if delta == 0 {
            return true;
        }
        let Some(area) = self.tile_area(loc) else {
            return false;
        };
        let gap = self.options.inner_gap.max(0);
        match &mut self.space_mut(loc).tree {
            Some(tree) => tree.resize(id, area, gap, horizontal, side, delta),
            None => false,
        }
    }

    /// Pointer resize by logical pixels. `left`/`top`: the edge being dragged.
    /// Tiled windows move the split next to that edge, or the opposite one if
    /// the edge is at the side of the screen: something always follows the hand.
    pub fn resize_by(&mut self, id: WindowId, dx: i32, dy: i32, left: bool, top: bool) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let (loc, floating) = (w.loc, w.floating);
        if w.fullscreen.is_some() {
            return;
        }
        let (dx, dy) = (dx.clamp(-100_000, 100_000), dy.clamp(-100_000, 100_000));
        if floating {
            let Some(mut r) = self.base_rect(id) else {
                return;
            };
            let grow = |len: i32, d: i32| len.saturating_add(d).max(REACH_MIN.min(len));
            let nw = grow(r.w, if left { -dx } else { dx });
            let nh = grow(r.h, if top { -dy } else { dy });
            if left {
                r.x += r.w - nw;
            }
            if top {
                r.y += r.h - nh;
            }
            (r.w, r.h) = (nw, nh);
            self.place_at(id, r);
        } else {
            match self.kind_of(loc) {
                LayoutKind::Dwindle => {
                    for (horizontal, edge, delta) in [(true, left, dx), (false, top, dy)] {
                        if !self.resize_tree(id, loc, horizontal, Some(edge), delta) {
                            self.resize_tree(id, loc, horizontal, Some(!edge), delta);
                        }
                    }
                }
                LayoutKind::Master => {
                    let Some(area) = self.tile_area(loc) else {
                        return;
                    };
                    let space = self.space_mut(loc);
                    let change = f64::from(dx) / f64::from(area.w.max(1));
                    space.master_ratio = (space.master_ratio + change).clamp(MIN_RATIO, MAX_RATIO);
                }
            }
        }
        self.sync();
    }

    /// Drop a dragged tiled window at a point: swap with the tile below it.
    pub fn drop_at(&mut self, id: WindowId, x: f64, y: f64) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        if w.floating {
            return;
        }
        let from = w.loc;
        let Some(output) = self.outputs.iter().find(|o| o.area.contains(x, y)) else {
            return;
        };
        let hatch = self.hatch_on.as_deref() == Some(&output.name);
        let to = if hatch {
            Loc::Hatch
        } else {
            Loc::Ws(output.active)
        };
        let tiles = self.tile_rects(to);
        let under = tiles
            .iter()
            .find(|(t, r)| *t != id && r.contains(x, y))
            .map(|(t, _)| *t);
        if from == to {
            if let Some(other) = under
                && let Some(tree) = &mut self.space_mut(to).tree
            {
                tree.swap(id, other);
            }
        } else {
            self.transfer_to(id, to, true);
            // Take the place of the tile under the pointer.
            if let Some(other) = under
                && let Some(tree) = &mut self.space_mut(to).tree
            {
                tree.swap(id, other);
            }
        }
        self.sync();
    }

    /// `None` while parked in the hatch or unknown.
    pub fn workspace_of(&self, id: WindowId) -> Option<WorkspaceId> {
        match self.windows.get(&id)?.loc {
            Loc::Ws(ws) => Some(ws),
            Loc::Hatch => None,
        }
    }
}

/// Smallest size a user can resize a floating window to.
const REACH_MIN: i32 = 20;
