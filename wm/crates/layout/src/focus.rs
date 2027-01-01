//! Which window has the keyboard, and moving that around.

use aerolith_types::{Direction, WindowId};

use crate::geom;
use crate::state::{Layout, Loc};

impl Layout {
    pub fn focused(&self) -> Option<WindowId> {
        self.front_output()?;
        self.space(self.front())?.history.last().copied()
    }

    /// Shows its workspace, or opens the hatch, if needed.
    pub fn focus(&mut self, id: WindowId) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let (loc, floating) = (w.loc, w.floating);
        // Another tiled window ends the fullscreen.
        if !floating
            && let Some(full) = self.fullscreen_in(loc)
            && full != id
            && let Some(f) = self.windows.get_mut(&full)
        {
            f.fullscreen = None;
        }
        self.reveal(id);
        self.touch(id);
        self.sync();
    }

    /// Brings the space of a window into view and the keyboard to its output.
    pub(crate) fn reveal(&mut self, id: WindowId) {
        match self.windows.get(&id).map(|w| w.loc) {
            Some(Loc::Hatch) => {
                if self.hatch_on.is_none() {
                    self.hatch_on = self.focused_output.clone();
                } else {
                    self.focused_output = self.hatch_on.clone();
                }
            }
            Some(Loc::Ws(ws)) => {
                self.switch_to(ws);
                if self.hatch_on == self.focused_output {
                    self.hatch_on = None;
                }
            }
            None => {}
        }
    }

    /// The best window from `candidates` (id, on another output) in `dir`.
    pub(crate) fn neighbour(
        &self,
        from: WindowId,
        dir: Direction,
        candidates: impl Iterator<Item = (WindowId, bool)>,
    ) -> Option<WindowId> {
        let start = self.base_rect(from)?;
        candidates
            .filter(|(id, _)| *id != from)
            .filter_map(|(id, far)| {
                let (apart, gap) = geom::score(start, self.base_rect(id)?, dir)?;
                let used = self.windows.get(&id)?.used;
                Some(((far, apart, gap, u64::MAX - used, id), id))
            })
            .min()
            .map(|(_, id)| id)
    }

    /// Nearest window in that direction by geometry, crossing outputs.
    pub fn focus_direction(&mut self, dir: Direction) {
        let found = self.focused().and_then(|from| {
            let here = self.front_output().map(|o| o.name.as_str());
            let mut candidates = Vec::new();
            for o in &self.outputs {
                let far = here != Some(o.name.as_str());
                let in_hatch = self.hatch_on.as_deref() == Some(o.name.as_str())
                    && !self.hatch.history.is_empty();
                let loc = if in_hatch {
                    Loc::Hatch
                } else {
                    Loc::Ws(o.active)
                };
                if let Some(space) = self.space(loc) {
                    candidates.extend(space.history.iter().map(|id| (*id, far)));
                }
            }
            self.neighbour(from, dir, candidates.into_iter())
        });
        match found {
            Some(id) => self.focus(id),
            None => {
                if let Some(name) = self.output_in_direction(dir) {
                    self.focus_output(&name);
                }
            }
        }
    }

    /// `forward` in layout order, wrapping around.
    pub fn focus_step(&mut self, forward: bool) {
        let Some(id) = self.focused() else { return };
        let Some(space) = self.space(self.front()) else {
            return;
        };
        let mut order = space.tiled();
        order.extend(&space.floating);
        let Some(at) = order.iter().position(|o| *o == id) else {
            return;
        };
        let step = if forward { 1 } else { order.len() - 1 };
        let next = order[(at + step) % order.len()];
        if next != id {
            self.focus(next);
        }
    }

    pub fn focus_last(&mut self) {
        let now = self.focused();
        if let Some(id) = self.history.iter().rev().copied().find(|h| Some(*h) != now) {
            self.focus(id);
        }
    }
}
