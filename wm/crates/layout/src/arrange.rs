//! Turning the state into rectangles.

use aerolith_types::{Rect, WindowId};

use crate::geom;
use crate::state::{Layout, Loc, Output};
use crate::tree::split_rect;
use crate::{FullscreenKind, LayoutKind, OutputArrangement, Placed};

/// Largest gap the config can ask for.
const MAX_GAP: i32 = 4096;

impl Layout {
    fn smart(&self, loc: Loc) -> bool {
        matches!(loc, Loc::Ws(_))
            && self.options.smart_gaps
            && self.space(loc).is_some_and(|s| s.tiled().len() == 1)
    }

    /// The area the tiles of a space divide, inside the outer gap.
    pub(crate) fn tile_area(&self, loc: Loc) -> Option<Rect> {
        let (_, usable) = self.areas(loc)?;
        if loc == Loc::Hatch || self.smart(loc) {
            return Some(usable);
        }
        Some(usable.inset(self.options.outer_gap.clamp(0, MAX_GAP)))
    }

    /// Rectangles of the tiled windows of a space, in layout order.
    pub(crate) fn tile_rects(&self, loc: Loc) -> Vec<(WindowId, Rect)> {
        let mut out = Vec::new();
        let (Some(area), Some(space)) = (self.tile_area(loc), self.space(loc)) else {
            return out;
        };
        let gap = self.options.inner_gap.clamp(0, MAX_GAP);
        match self.kind_of(loc) {
            LayoutKind::Dwindle => {
                if let Some(tree) = &space.tree {
                    tree.rects(area, gap, &mut out);
                }
            }
            LayoutKind::Master => {
                let tiled = space.tiled();
                match tiled.split_first() {
                    None => {}
                    Some((first, [])) => out.push((*first, area)),
                    Some((first, stack)) => {
                        let (left, right) = split_rect(area, true, space.master_ratio, gap);
                        out.push((*first, left));
                        let n = stack.len() as i64;
                        let gap = if n > 1 {
                            gap.min((right.h - n as i32).max(0) / (n as i32 - 1))
                        } else {
                            0
                        };
                        let avail = i64::from(right.h - gap * (n as i32 - 1));
                        for (i, id) in stack.iter().enumerate() {
                            let i = i as i64;
                            let top = (avail * i / n) as i32;
                            let bottom = (avail * (i + 1) / n) as i32;
                            let y = right.y + top + gap * i as i32;
                            let h = (bottom - top).max(1);
                            let y = y.min(right.bottom() - h);
                            out.push((*id, Rect::new(right.x, y, right.w, h)));
                        }
                    }
                }
            }
        }
        out
    }

    /// The rectangle a window has when nothing is fullscreen.
    pub(crate) fn base_rect(&self, id: WindowId) -> Option<Rect> {
        let w = self.windows.get(&id)?;
        if w.floating {
            let (_, usable) = self.areas(w.loc)?;
            let (rect, from) = w.float?;
            Some(geom::transfer(rect, from, usable))
        } else {
            self.tile_rects(w.loc)
                .into_iter()
                .find(|(t, _)| *t == id)
                .map(|(_, r)| r)
        }
    }

    fn placed(
        &self,
        id: WindowId,
        tile: Option<Rect>,
        focused: Option<WindowId>,
    ) -> Option<Placed> {
        let w = self.windows.get(&id)?;
        let (area, usable) = self.areas(w.loc)?;
        let rect = match w.fullscreen {
            Some(FullscreenKind::Full) => area,
            Some(FullscreenKind::Maximized) => usable,
            None => match tile {
                Some(t) => t,
                None => self.base_rect(id)?,
            },
        };
        Some(Placed {
            id,
            rect,
            floating: w.floating,
            fullscreen: w.fullscreen,
            focused: focused == Some(id),
            hatch: w.loc == Loc::Hatch,
            border: w.fullscreen.is_none() && (w.floating || !self.smart(w.loc)),
        })
    }

    /// Appends the visible windows of a space, bottom to top.
    fn place_space(&self, loc: Loc, focused: Option<WindowId>, out: &mut Vec<Placed>) {
        let Some(space) = self.space(loc) else { return };
        let full = self.fullscreen_in(loc);
        match full {
            Some(full) => out.extend(self.placed(full, None, focused)),
            None => out.extend(
                self.tile_rects(loc)
                    .into_iter()
                    .filter_map(|(id, r)| self.placed(id, Some(r), focused)),
            ),
        }
        let mut floating: Vec<WindowId> = space
            .floating
            .iter()
            .copied()
            .filter(|id| full.is_none_or(|f| *id != f && self.above(*id, f)))
            .collect();
        floating.sort_by_key(|id| self.windows.get(id).map(|w| w.raised));
        out.extend(
            floating
                .into_iter()
                .filter_map(|id| self.placed(id, None, focused)),
        );
    }

    fn arrange_output(&self, o: &Output, focused: Option<WindowId>) -> OutputArrangement {
        let mut windows = Vec::new();
        self.place_space(Loc::Ws(o.active), focused, &mut windows);
        let hatch_open = self.hatch_on.as_deref() == Some(o.name.as_str());
        if hatch_open {
            self.place_space(Loc::Hatch, focused, &mut windows);
        }
        let fullscreen = windows
            .iter()
            .rev()
            .find(|p| p.fullscreen == Some(FullscreenKind::Full))
            .map(|p| p.id);
        OutputArrangement {
            output: o.name.clone(),
            workspace: o.active,
            windows,
            fullscreen,
            hatch_open,
        }
    }

    pub fn arrange(&self) -> Vec<OutputArrangement> {
        let focused = self.focused();
        self.outputs
            .iter()
            .map(|o| self.arrange_output(o, focused))
            .collect()
    }

    /// The rectangle a window has, or would have if its workspace were shown.
    pub fn rect_of(&self, id: WindowId) -> Option<Rect> {
        self.placed(id, None, None).map(|p| p.rect)
    }
}
